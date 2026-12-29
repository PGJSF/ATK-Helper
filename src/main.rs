#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod hid;
mod icon;
mod tray;
mod ui;

use crate::config::{AppConfig, RETRY_RATE_SECS, battery_color_rgb, is_autostart_enabled};
use crate::hid::{MouseStatus, poll_once, send_setting};
use crate::icon::render_icon_rgba;
use crate::tray::{TrayEvent, TrayHandle, spawn_tray};
use crate::ui::{
    AtkHelperApp, POPUP_HEIGHT, POPUP_WIDTH, SharedState, WorkerCmd, find_popup_hwnd,
    show_popup_window,
};
use eframe::egui;
use hidapi::HidApi;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
fn enable_dpi_awareness() {
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn render_current_icon(cfg: &AppConfig, mouse: &MouseStatus) -> (icon::RenderedIcon, String) {
    let text = if mouse.connected {
        mouse
            .battery_pct
            .map(|b| b.to_string())
            .unwrap_or_else(|| "-".to_string())
    } else {
        "-".to_string()
    };
    let fg = battery_color_rgb(mouse.wired, mouse.battery_pct);
    let rendered = render_icon_rgba(&text, fg, None, cfg.icon_bold);
    let tooltip = if let Some(name) = mouse.model_name {
        match mouse.battery_pct {
            Some(pct) => format!("{name} ({pct}%)"),
            None => name.to_string(),
        }
    } else {
        "No Mouse Detected".to_string()
    };
    (rendered, tooltip)
}

fn spawn_hid_worker(
    shared: Arc<Mutex<SharedState>>,
    tray: TrayHandle,
    egui_ctx_slot: Arc<Mutex<Option<egui::Context>>>,
    cmd_rx: mpsc::Receiver<WorkerCmd>,
) {
    thread::Builder::new()
        .name("atk-hid-worker".to_string())
        .spawn(move || {
            let mut api = match HidApi::new() {
                Ok(a) => a,
                Err(_) => return,
            };

            let mut next_poll_at = Instant::now();

            loop {
                let now = Instant::now();
                let wait = next_poll_at.saturating_duration_since(now);
                let mut do_poll = false;
                let mut force_read_settings = false;

                match cmd_rx.recv_timeout(wait) {
                    Ok(WorkerCmd::RefreshNow) => {
                        do_poll = true;
                        force_read_settings = true;
                    }
                    Ok(WorkerCmd::ApplyMouseSetting(cmd)) => {
                        let _ = send_setting(&mut api, &cmd);
                    }
                    Ok(WorkerCmd::ConfigChanged) => {
                        // Recalculate next poll deadline based on updated poll_rate_secs
                        let poll_secs = {
                            let g = shared.lock().unwrap();
                            if !g.mouse.connected || g.mouse.wired || g.mouse.sleeping {
                                RETRY_RATE_SECS
                            } else {
                                g.config.poll_rate_secs
                            }
                        };
                        next_poll_at = Instant::now() + Duration::from_secs(poll_secs);
                    }
                    Ok(WorkerCmd::Shutdown) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        do_poll = true;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }

                if do_poll {
                    let prev_mouse = {
                        let g = shared.lock().unwrap();
                        g.mouse.clone()
                    };
                    let updated_mouse = poll_once(&mut api, &prev_mouse, force_read_settings);

                    let (poll_secs, state_changed) = {
                        let mut g = shared.lock().unwrap();
                        let use_hw_settings = force_read_settings
                            || (!g.mouse.settings_synced && updated_mouse.settings_synced);
                        let icon_changed = g.mouse.connected != updated_mouse.connected
                            || g.mouse.battery_pct != updated_mouse.battery_pct
                            || g.mouse.wired != updated_mouse.wired
                            || g.mouse.model_name != updated_mouse.model_name;
                        let settings_changed =
                            use_hw_settings && g.mouse.settings != updated_mouse.settings;

                        let latest_settings = g.mouse.settings.clone();
                        g.mouse = updated_mouse;
                        if !use_hw_settings {
                            g.mouse.settings = latest_settings;
                        }

                        // Only re-render the 256x256 icon and update Win32 HICON when something
                        // actually changed (eliminates ~8% idle CPU churn in wired/retry mode).
                        if icon_changed || force_read_settings {
                            let (rendered, tooltip) = render_current_icon(&g.config, &g.mouse);
                            g.icon = rendered.clone();
                            g.icon_version = g.icon_version.wrapping_add(1);
                            tray.update_icon(rendered, tooltip);
                        }

                        let next_secs =
                            if !g.mouse.connected || g.mouse.wired || g.mouse.sleeping {
                                RETRY_RATE_SECS
                            } else {
                                g.config.poll_rate_secs
                            };
                        (next_secs, icon_changed || settings_changed || force_read_settings)
                    };

                    if state_changed {
                        if let Ok(slot) = egui_ctx_slot.lock() {
                            if let Some(ctx) = slot.as_ref() {
                                ctx.request_repaint();
                            }
                        }
                    }

                    next_poll_at = Instant::now() + Duration::from_secs(poll_secs);
                }
            }
        })
        .expect("failed to spawn HID worker thread");
}

#[cfg(windows)]
fn acquire_single_instance_guard() -> Option<windows_sys::Win32::Foundation::HANDLE> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name: Vec<u16> = OsStr::new("Global\\ATK_Helper_SingleInstance")
        .encode_wide()
        .chain(Some(0))
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(handle);
        }
        return None;
    }
    Some(handle)
}

fn main() {
    #[cfg(windows)]
    let _instance_guard = match acquire_single_instance_guard() {
        Some(h) => h,
        None => return,
    };

    #[cfg(windows)]
    enable_dpi_awareness();

    let cfg = AppConfig::load();
    let autostart = is_autostart_enabled();
    let initial_mouse = MouseStatus::default();
    let (initial_icon, initial_tooltip) = render_current_icon(&cfg, &initial_mouse);

    let (tray_handle, tray_rx) =
        spawn_tray(initial_icon.clone(), initial_tooltip).expect("failed to initialize tray icon");

    let shared = Arc::new(Mutex::new(SharedState {
        config: cfg,
        mouse: initial_mouse,
        autostart,
        icon: initial_icon,
        icon_version: 1,
    }));

    let egui_ctx_slot: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let popup_hwnd = Arc::new(AtomicIsize::new(0));
    let popup_visible = Arc::new(AtomicBool::new(false));
    let popup_hidden_at: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    let (worker_tx, worker_rx) = mpsc::channel::<WorkerCmd>();
    let (ui_tx, ui_rx) = mpsc::channel::<TrayEvent>();

    // Bridge tray events to UI and wake hidden eframe window immediately
    {
        let ctx_slot = Arc::clone(&egui_ctx_slot);
        let worker_tx_bridge = worker_tx.clone();
        let tray_bridge = tray_handle.clone();
        let popup_hwnd_bridge = Arc::clone(&popup_hwnd);
        let popup_visible_bridge = Arc::clone(&popup_visible);
        let popup_hidden_at_bridge = Arc::clone(&popup_hidden_at);
        thread::Builder::new()
            .name("atk-tray-bridge".to_string())
            .spawn(move || {
                while let Ok(ev) = tray_rx.recv() {
                    match &ev {
                        TrayEvent::LeftClick => {
                            let is_visible = popup_visible_bridge.load(Ordering::SeqCst);
                            if !is_visible {
                                // Ignore click right after a focus-out hide (prevents closing
                                // via focus-loss and immediately re-opening on the same click).
                                let recently_hidden = popup_hidden_at_bridge
                                    .lock()
                                    .ok()
                                    .and_then(|g| *g)
                                    .map(|t| t.elapsed() < Duration::from_millis(350))
                                    .unwrap_or(false);
                                if recently_hidden {
                                    continue;
                                }
                            }
                            let _ = ui_tx.send(ev);
                            if !is_visible {
                                // Win32 stops sending WM_PAINT to hidden windows, so showing
                                // the HWND directly wakes eframe's event loop reliably.
                                let mut hwnd = popup_hwnd_bridge.load(Ordering::SeqCst);
                                if hwnd == 0 {
                                    hwnd = find_popup_hwnd();
                                    if hwnd != 0 {
                                        popup_hwnd_bridge.store(hwnd, Ordering::SeqCst);
                                    }
                                }
                                show_popup_window(hwnd);
                            }
                            if let Ok(slot) = ctx_slot.lock() {
                                if let Some(ctx) = slot.as_ref() {
                                    ctx.request_repaint();
                                }
                            }
                            continue;
                        }
                        TrayEvent::Refresh | TrayEvent::DeviceChanged => {
                            let _ = worker_tx_bridge.send(WorkerCmd::RefreshNow);
                        }
                        TrayEvent::Exit => {
                            let _ = worker_tx_bridge.send(WorkerCmd::Shutdown);
                            let _ = ui_tx.send(ev);
                            if let Ok(slot) = ctx_slot.lock() {
                                if let Some(ctx) = slot.as_ref() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    ctx.request_repaint();
                                }
                            }
                            tray_bridge.shutdown();
                            // Ensure process exits even if hidden eframe event loop never wakes up
                            thread::sleep(Duration::from_millis(250));
                            std::process::exit(0);
                        }
                    }
                    let _ = ui_tx.send(ev);
                    if let Ok(slot) = ctx_slot.lock() {
                        if let Some(ctx) = slot.as_ref() {
                            ctx.request_repaint();
                        }
                    }
                }
            })
            .expect("failed to spawn tray bridge thread");
    }

    spawn_hid_worker(
        Arc::clone(&shared),
        tray_handle.clone(),
        Arc::clone(&egui_ctx_slot),
        worker_rx,
    );

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ATK Helper")
            .with_inner_size([POPUP_WIDTH, POPUP_HEIGHT])
            .with_position([-32000.0, -32000.0])
            .with_resizable(false)
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_visible(false),
        ..Default::default()
    };

    let tray_for_cleanup = tray_handle.clone();
    let worker_for_cleanup = worker_tx.clone();

    let _ = eframe::run_native(
        "ATK Helper",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(AtkHelperApp::new(
                cc,
                shared,
                worker_tx,
                ui_rx,
                tray_handle,
                egui_ctx_slot,
                popup_hwnd,
                popup_visible,
                popup_hidden_at,
            )))
        }),
    );

    let _ = worker_for_cleanup.send(WorkerCmd::Shutdown);
    tray_for_cleanup.shutdown();

    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::Foundation::CloseHandle(_instance_guard);
    }
}

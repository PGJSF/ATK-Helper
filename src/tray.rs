use crate::icon::{RenderedIcon, create_hicon_from_rgba};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetCursorPos, GetMessageW, GetWindowLongPtrW,
    HICON, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetForegroundWindow, SetWindowLongPtrW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_DEVICECHANGE, WM_LBUTTONDOWN, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};

const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const WM_APP_UPDATE_ICON: u32 = WM_APP + 2;

const CMD_REFRESH: usize = 1001;
const CMD_EXIT: usize = 1002;
const TRAY_UID: u32 = 1;

#[derive(Debug, Clone)]
pub enum TrayEvent {
    LeftClick,
    Refresh,
    DeviceChanged,
    Exit,
}

struct PendingUpdate {
    icon: RenderedIcon,
    tooltip: String,
}

#[derive(Clone)]
pub struct TrayHandle {
    hwnd: isize,
    pending: Arc<Mutex<Option<PendingUpdate>>>,
    stopped: Arc<AtomicBool>,
}

impl TrayHandle {
    pub fn update_icon(&self, icon: RenderedIcon, tooltip: String) {
        if self.stopped.load(Ordering::SeqCst) {
            return;
        }
        if let Ok(mut guard) = self.pending.lock() {
            *guard = Some(PendingUpdate { icon, tooltip });
        }
        unsafe {
            PostMessageW(self.hwnd as HWND, WM_APP_UPDATE_ICON, 0, 0);
        }
    }

    pub fn shutdown(&self) {
        if self.stopped.load(Ordering::SeqCst) {
            return;
        }
        unsafe {
            PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0);
        }
        let deadline = Instant::now() + Duration::from_millis(300);
        while !self.stopped.load(Ordering::SeqCst) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

struct TrayWindowState {
    event_tx: mpsc::Sender<TrayEvent>,
    pending: Arc<Mutex<Option<PendingUpdate>>>,
    stopped: Arc<AtomicBool>,
    taskbar_created_msg: u32,
    current_hicon: HICON,
    current_tooltip: String,
    icon_added: bool,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn write_tooltip(dst: &mut [u16; 128], text: &str) {
    dst.fill(0);
    for (i, ch) in OsStr::new(text).encode_wide().take(127).enumerate() {
        dst[i] = ch;
    }
}

unsafe fn add_or_modify_tray(hwnd: HWND, state: &mut TrayWindowState, modify: bool) {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_UID;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY_CALLBACK;
    nid.hIcon = state.current_hicon;
    write_tooltip(&mut nid.szTip, &state.current_tooltip);

    let op = if modify && state.icon_added {
        NIM_MODIFY
    } else {
        NIM_ADD
    };
    let ok = unsafe { Shell_NotifyIconW(op, &nid) };
    if ok != 0 {
        state.icon_added = true;
    } else if op == NIM_MODIFY {
        // If modify failed (e.g. taskbar restarted), try re-adding
        if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) } != 0 {
            state.icon_added = true;
        }
    }
}

unsafe fn remove_tray(hwnd: HWND, state: &mut TrayWindowState) {
    if !state.icon_added {
        return;
    }
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_UID;
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
    state.icon_added = false;
}

unsafe fn show_context_menu(hwnd: HWND, event_tx: &mpsc::Sender<TrayEvent>) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let refresh_label = to_wide_null("Refresh / Rescan");
        let exit_label = to_wide_null("Exit");
        AppendMenuW(menu, MF_STRING, CMD_REFRESH, refresh_label.as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_EXIT, exit_label.as_ptr());

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);

        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);

        match cmd as usize {
            CMD_REFRESH => {
                let _ = event_tx.send(TrayEvent::Refresh);
            }
            CMD_EXIT => {
                let _ = event_tx.send(TrayEvent::Exit);
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayWindowState };
    if state_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let state = unsafe { &mut *state_ptr };

    if state.taskbar_created_msg != 0 && msg == state.taskbar_created_msg {
        state.icon_added = false;
        unsafe {
            add_or_modify_tray(hwnd, state, false);
        }
        return 0;
    }

    match msg {
        WM_TRAY_CALLBACK => {
            let mouse_msg = (lparam & 0xFFFF) as u32;
            match mouse_msg {
                WM_LBUTTONDOWN => {
                    let _ = state.event_tx.send(TrayEvent::LeftClick);
                }
                WM_RBUTTONUP => unsafe {
                    show_context_menu(hwnd, &state.event_tx);
                },
                _ => {}
            }
            0
        }
        WM_APP_UPDATE_ICON => {
            let update = state.pending.lock().ok().and_then(|mut g| g.take());
            if let Some(upd) = update {
                let new_hicon = create_hicon_from_rgba(&upd.icon);
                if !new_hicon.is_null() {
                    let old = state.current_hicon;
                    state.current_hicon = new_hicon;
                    state.current_tooltip = upd.tooltip;
                    unsafe {
                        add_or_modify_tray(hwnd, state, true);
                        if !old.is_null() {
                            DestroyIcon(old);
                        }
                    }
                }
            }
            0
        }
        WM_DEVICECHANGE => {
            let _ = state.event_tx.send(TrayEvent::DeviceChanged);
            0
        }
        WM_CLOSE => {
            unsafe {
                remove_tray(hwnd, state);
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                remove_tray(hwnd, state);
                if !state.current_hicon.is_null() {
                    DestroyIcon(state.current_hicon);
                    state.current_hicon = std::ptr::null_mut();
                }
                state.stopped.store(true, Ordering::SeqCst);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(state_ptr));
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Spawns the hidden Win32 tray window thread and returns a handle + event receiver.
pub fn spawn_tray(
    initial_icon: RenderedIcon,
    initial_tooltip: String,
) -> Result<(TrayHandle, mpsc::Receiver<TrayEvent>), String> {
    let (event_tx, event_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<isize, String>>(1);
    let pending = Arc::new(Mutex::new(None));
    let pending_thread = Arc::clone(&pending);
    let stopped = Arc::new(AtomicBool::new(false));
    let stopped_thread = Arc::clone(&stopped);

    thread::Builder::new()
        .name("atk-tray".to_string())
        .spawn(move || unsafe {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class_name = to_wide_null("ATK_Helper_TrayWnd");

            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let title = to_wide_null("ATK Helper Tray");
            // Top-level hidden window (not HWND_MESSAGE) so it receives TaskbarCreated & WM_DEVICECHANGE
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            );

            if hwnd.is_null() {
                let _ = ready_tx.send(Err("CreateWindowExW failed".to_string()));
                return;
            }

            let taskbar_msg_name = to_wide_null("TaskbarCreated");
            let taskbar_created_msg = RegisterWindowMessageW(taskbar_msg_name.as_ptr());

            let initial_hicon = create_hicon_from_rgba(&initial_icon);
            let state = Box::new(TrayWindowState {
                event_tx,
                pending: pending_thread,
                stopped: stopped_thread,
                taskbar_created_msg,
                current_hicon: initial_hicon,
                current_tooltip: initial_tooltip,
                icon_added: false,
            });
            let state_ptr = Box::into_raw(state);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

            add_or_modify_tray(hwnd, &mut *state_ptr, false);

            let _ = ready_tx.send(Ok(hwnd as isize));

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .map_err(|e| format!("Failed to spawn tray thread: {e}"))?;

    let hwnd = ready_rx
        .recv()
        .map_err(|e| format!("Tray thread startup error: {e}"))??;

    Ok((
        TrayHandle {
            hwnd,
            pending,
            stopped,
        },
        event_rx,
    ))
}

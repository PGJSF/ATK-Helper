use hidapi::{HidApi, HidDevice};
use std::ffi::CString;
use std::thread;
use std::time::Duration;

pub const RESPONSE_DELAY_MS: u64 = 100;
pub const READ_TIMEOUT_MS: i32 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    P1,
    P2,
}

impl Protocol {
    pub fn label(self) -> &'static str {
        match self {
            Protocol::P1 => "Protocol 1",
            Protocol::P2 => "Protocol 2",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MouseModel {
    pub name: &'static str,
    pub vid: u16,
    pub wireless_pid: u16,
    pub wired_pid: Option<u16>,
    pub usage_page: u16,
    pub usage: u16,
    pub protocol: Protocol,
    pub max_polling_hz: u16,
}

pub const SUPPORTED_MODELS: &[MouseModel] = &[
    MouseModel {
        name: "ATK F1 Ultimate",
        vid: 0x373B,
        wireless_pid: 0x1031,
        wired_pid: Some(0x102E),
        usage_page: 0xFF02,
        usage: 0x0002,
        protocol: Protocol::P1,
        max_polling_hz: 8000,
    },
    MouseModel {
        name: "ATK A9 Ultimate",
        vid: 0x373B,
        wireless_pid: 0x11D9,
        wired_pid: Some(0x11B6),
        usage_page: 0xFF02,
        usage: 0x0002,
        protocol: Protocol::P1,
        max_polling_hz: 8000,
    },
    MouseModel {
        name: "ATK Zero",
        vid: 0x373B,
        wireless_pid: 0x1155,
        wired_pid: Some(0x1154),
        usage_page: 0xFF05,
        usage: 0x0001,
        protocol: Protocol::P2,
        max_polling_hz: 8000,
    },
    MouseModel {
        name: "VXE MAD R",
        vid: 0x373B,
        wireless_pid: 0x104D,
        wired_pid: Some(0x103F),
        usage_page: 0xFF02,
        usage: 0x0002,
        protocol: Protocol::P1,
        max_polling_hz: 8000,
    },
    MouseModel {
        name: "VXE MAD R Major+",
        vid: 0x373B,
        wireless_pid: 0x1040,
        wired_pid: Some(0x104C),
        usage_page: 0xFF02,
        usage: 0x0002,
        protocol: Protocol::P1,
        max_polling_hz: 8000,
    },
    MouseModel {
        name: "VXE R1 Pro Max",
        vid: 0x3554,
        wireless_pid: 0xF58A,
        wired_pid: Some(0xF58C),
        usage_page: 0xFF02,
        usage: 0x0002,
        protocol: Protocol::P1,
        max_polling_hz: 1000,
    },
    MouseModel {
        name: "VXE R1 Pro (4K)",
        vid: 0x3554,
        wireless_pid: 0xF505,
        wired_pid: Some(0xF58C),
        usage_page: 0xFF02,
        usage: 0x0002,
        protocol: Protocol::P1,
        max_polling_hz: 4000,
    },
    MouseModel {
        name: "VXE R1 SE+",
        vid: 0x3554,
        wireless_pid: 0xF58E,
        wired_pid: Some(0xF58F),
        usage_page: 0xFF02,
        usage: 0x0002,
        protocol: Protocol::P1,
        max_polling_hz: 1000,
    },
    MouseModel {
        name: "VXE R1 SE+",
        vid: 0x373B,
        wireless_pid: 0x1085,
        wired_pid: None,
        usage_page: 0xFF02,
        usage: 0x0002,
        protocol: Protocol::P1,
        max_polling_hz: 1000,
    },
    MouseModel {
        name: "VGN F1 Pro",
        vid: 0x3554,
        wireless_pid: 0xF503,
        wired_pid: Some(0xF502),
        usage_page: 0xFF02,
        usage: 0x0002,
        protocol: Protocol::P1,
        max_polling_hz: 4000,
    },
];

#[derive(Debug, Clone)]
pub struct DetectedDevice {
    pub model: &'static MouseModel,
    pub path: CString,
    pub is_wired_pid: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MouseSettings {
    pub active_dpi_stage: usize,
    pub dpi_stages: Vec<u16>,
    pub dpi_colors: Vec<[u8; 3]>,
    pub polling_rate_hz: u16,
    pub lod_mm: u8,
    pub debounce_ms: u8,
    pub motion_sync: bool,
    pub ripple_control: bool,
    pub angle_snapping: bool,
    pub sleep_timeout_secs: u16,
}

pub const DEFAULT_DPI_COLORS: [[u8; 3]; 4] = [
    [0xF8, 0x71, 0x71],
    [0x5B, 0xB8, 0xFF],
    [0x4A, 0xDE, 0x80],
    [0xFA, 0xCC, 0x15],
];

impl Default for MouseSettings {
    fn default() -> Self {
        Self {
            active_dpi_stage: 1,
            dpi_stages: vec![400, 800, 1600, 3200],
            dpi_colors: DEFAULT_DPI_COLORS.to_vec(),
            polling_rate_hz: 1000,
            lod_mm: 1,
            debounce_ms: 2,
            motion_sync: true,
            ripple_control: false,
            angle_snapping: false,
            sleep_timeout_secs: 120,
        }
    }
}

impl MouseSettings {
    pub fn active_dpi(&self) -> u16 {
        self.dpi_stages
            .get(self.active_dpi_stage)
            .copied()
            .or_else(|| self.dpi_stages.first().copied())
            .unwrap_or(800)
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum MouseSettingCommand {
    SetDpiStages {
        stages: Vec<u16>,
        active_stage: usize,
    },
    SetDpiColor {
        stage: usize,
        rgb: [u8; 3],
    },
    SetPollingRate(u16),
    SetLod(u8),
    SetDebounce(u8),
    SetMotionSync(bool),
    SetRippleControl(bool),
    SetAngleSnapping(bool),
    SetSleepTimeout(u16),
}

#[derive(Debug, Clone)]
pub struct MouseStatus {
    pub connected: bool,
    pub model_name: Option<&'static str>,
    pub protocol: Option<Protocol>,
    pub max_polling_hz: u16,
    pub battery_pct: Option<u8>,
    pub wired: bool,
    /// True when dongle is present but mouse did not reply (likely sleeping).
    pub sleeping: bool,
    /// True when `settings` were freshly loaded from device EEPROM.
    pub settings_synced: bool,
    pub settings: MouseSettings,
}

impl Default for MouseStatus {
    fn default() -> Self {
        Self {
            connected: false,
            model_name: None,
            protocol: None,
            max_polling_hz: 1000,
            battery_pct: None,
            wired: false,
            sleeping: false,
            settings_synced: false,
            settings: MouseSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryReading {
    pub battery_pct: Option<u8>,
    pub wired: bool,
}

/// Protocol adapter trait for reading/writing mouse settings via HID.
pub trait MouseProtocolAdapter {
    fn query_battery(&self, dev: &HidDevice, fallback_wired: bool) -> Option<BatteryReading>;

    fn query_settings(&self, _dev: &HidDevice) -> Option<MouseSettings> {
        None
    }

    fn apply_setting(
        &self,
        _dev: &HidDevice,
        _cmd: &MouseSettingCommand,
        _wired: bool,
    ) -> Result<(), String> {
        Err("Write not supported for this protocol".to_string())
    }
}

pub struct P1ProtocolAdapter;
pub struct P2ProtocolAdapter;

pub fn adapter_for(protocol: Protocol) -> &'static dyn MouseProtocolAdapter {
    match protocol {
        Protocol::P1 => &P1ProtocolAdapter,
        Protocol::P2 => &P2ProtocolAdapter,
    }
}

pub fn build_p1_frame(cmd: u8, status: u8, addr: u16, len: u8, data: &[u8]) -> [u8; 17] {
    let mut req = [0u8; 17];
    req[0] = 0x08;
    req[1] = cmd;
    req[2] = status;
    req[3] = (addr >> 8) as u8;
    req[4] = (addr & 0xFF) as u8;
    req[5] = len;
    let copy_len = data.len().min(10);
    req[6..6 + copy_len].copy_from_slice(&data[..copy_len]);
    let sum: u8 = req[..16].iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    req[16] = 0x55u8.wrapping_sub(sum);
    req
}

pub fn verify_p1_checksum(resp: &[u8]) -> bool {
    if resp.len() < 17 {
        return false;
    }
    let sum: u8 = resp[..17].iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    sum == 0x55
}

pub fn build_p1_battery_request() -> [u8; 17] {
    build_p1_frame(0x04, 0x00, 0x0000, 0x00, &[])
}

pub fn parse_p1_battery_response(resp: &[u8], fallback_wired: bool) -> Option<BatteryReading> {
    if resp.len() < 8 {
        return None;
    }
    let battery = resp[6];
    if battery > 100 {
        return None;
    }
    let wired = resp[7] != 0 || fallback_wired;
    Some(BatteryReading {
        battery_pct: Some(battery),
        wired,
    })
}

pub fn build_p2_battery_request(wired: bool) -> [u8; 64] {
    let mut req = [0u8; 64];
    req[0] = 0x08;
    req[1] = if wired { 0x7C } else { 0x7D };
    req[2] = 0x72;
    req[3] = 0x02;
    req[5] = if wired { 0x00 } else { 0x01 };
    req[6] = 0x07;
    req[7] = 0x01;
    req
}

pub fn parse_p2_battery_response(resp: &[u8], wired: bool) -> Option<BatteryReading> {
    if resp.len() < 8 || resp[1] != 0x72 || resp[5] != 0x07 {
        return None;
    }
    if wired {
        Some(BatteryReading {
            battery_pct: None,
            wired: true,
        })
    } else {
        let battery = resp[7];
        if battery > 100 {
            return None;
        }
        Some(BatteryReading {
            battery_pct: Some(battery),
            wired: false,
        })
    }
}

pub fn p1_pair(val: u8) -> [u8; 2] {
    [val, 0x55u8.wrapping_sub(val)]
}

pub fn parse_p1_pair(bytes: &[u8]) -> Option<u8> {
    if bytes.len() < 2 {
        return None;
    }
    if bytes[0].wrapping_add(bytes[1]) == 0x55 {
        Some(bytes[0])
    } else {
        None
    }
}

pub fn polling_hz_to_p1_code(hz: u16) -> Option<u8> {
    match hz {
        125 => Some(0x08),
        250 => Some(0x04),
        500 => Some(0x02),
        1000 => Some(0x01),
        2000 => Some(0x10),
        4000 => Some(0x20),
        8000 => Some(0x40),
        _ => None,
    }
}

pub fn p1_code_to_polling_hz(code: u8) -> Option<u16> {
    match code {
        0x08 => Some(125),
        0x04 => Some(250),
        0x02 => Some(500),
        0x01 => Some(1000),
        0x10 => Some(2000),
        0x20 => Some(4000),
        0x40 => Some(8000),
        _ => None,
    }
}

pub fn p1_code_to_dpi(code: u8) -> u16 {
    (code as u16 + 1) * 50
}

pub fn dpi_to_p1_code(dpi: u16) -> u8 {
    let clamped = dpi.clamp(50, 12800);
    let rounded = (clamped + 25) / 50 * 50;
    ((rounded / 50).saturating_sub(1)).min(255) as u8
}

pub fn encode_p1_dpi_record(dpi: u16) -> [u8; 4] {
    let code = dpi_to_p1_code(dpi);
    let chk = 0x55u8.wrapping_sub(code.wrapping_mul(2));
    [code, code, 0x00, chk]
}

pub fn decode_p1_dpi_record(rec: &[u8]) -> Option<u16> {
    if rec.len() < 4 {
        return None;
    }
    let sum = rec[0]
        .wrapping_add(rec[1])
        .wrapping_add(rec[2])
        .wrapping_add(rec[3]);
    if sum != 0x55 {
        return None;
    }
    Some(p1_code_to_dpi(rec[0]))
}

pub fn encode_p1_dpi_color(rgb: [u8; 3]) -> [u8; 4] {
    let sum = rgb[0].wrapping_add(rgb[1]).wrapping_add(rgb[2]);
    let chk = 0x55u8.wrapping_sub(sum);
    [rgb[0], rgb[1], rgb[2], chk]
}

pub fn decode_p1_dpi_color(rec: &[u8]) -> Option<[u8; 3]> {
    if rec.len() < 4 {
        return None;
    }
    let sum = rec[0]
        .wrapping_add(rec[1])
        .wrapping_add(rec[2])
        .wrapping_add(rec[3]);
    if sum != 0x55 {
        return None;
    }
    Some([rec[0], rec[1], rec[2]])
}

fn p1_exchange(dev: &HidDevice, req: &[u8; 17], expected_cmd: u8) -> Option<[u8; 17]> {
    dev.write(req).ok()?;
    thread::sleep(Duration::from_millis(60));
    let mut resp = [0u8; 64];
    for _ in 0..3 {
        match dev.read_timeout(&mut resp, READ_TIMEOUT_MS) {
            Ok(n) if n >= 17 && verify_p1_checksum(&resp[..17]) && resp[1] == expected_cmd => {
                let mut out = [0u8; 17];
                out.copy_from_slice(&resp[..17]);
                return Some(out);
            }
            Ok(n) if n >= 17 => continue,
            _ => return None,
        }
    }
    None
}

fn p1_read_eeprom(dev: &HidDevice, addr: u16, len: u8) -> Option<[u8; 10]> {
    let req = build_p1_frame(0x08, 0x00, addr, len, &[]);
    let resp = p1_exchange(dev, &req, 0x08)?;
    if resp[2] != 0x00 {
        return None;
    }
    let mut data = [0u8; 10];
    data.copy_from_slice(&resp[6..16]);
    Some(data)
}

fn p1_write_eeprom(dev: &HidDevice, addr: u16, data: &[u8]) -> Result<(), String> {
    let req = build_p1_frame(0x07, 0x00, addr, data.len() as u8, data);
    let resp = p1_exchange(dev, &req, 0x07)
        .ok_or_else(|| format!("No valid write response for 0x{addr:04x}"))?;
    if resp[2] != 0x00 {
        return Err(format!("Write rejected for 0x{addr:04x} (status=0x{:02x})", resp[2]));
    }
    Ok(())
}

impl MouseProtocolAdapter for P1ProtocolAdapter {
    fn query_battery(&self, dev: &HidDevice, fallback_wired: bool) -> Option<BatteryReading> {
        let req = build_p1_battery_request();
        let resp = p1_exchange(dev, &req, 0x04)?;
        parse_p1_battery_response(&resp, fallback_wired)
    }

    fn query_settings(&self, dev: &HidDevice) -> Option<MouseSettings> {
        let mut s = MouseSettings::default();

        // System row 0x0000: polling rate, stage count, active stage
        let sys = p1_read_eeprom(dev, 0x0000, 10)?;
        if let Some(code) = parse_p1_pair(&sys[0..2]) {
            if let Some(hz) = p1_code_to_polling_hz(code) {
                s.polling_rate_hz = hz;
            }
        }
        let stage_count = parse_p1_pair(&sys[2..4])
            .map(|v| (v as usize).clamp(1, 4))
            .unwrap_or(1);
        let active_stage = parse_p1_pair(&sys[4..6])
            .map(|v| (v as usize).min(stage_count.saturating_sub(1)))
            .unwrap_or(0);
        s.active_dpi_stage = active_stage;

        // LOD 0x000a
        if let Some(lod_data) = p1_read_eeprom(dev, 0x000a, 2) {
            if let Some(lod) = parse_p1_pair(&lod_data[0..2]) {
                s.lod_mm = lod.clamp(1, 2);
            }
        }

        // DPI stage records at 0x000c (4 bytes per stage)
        let mut stages = Vec::with_capacity(stage_count);
        if let Some(d0) = p1_read_eeprom(dev, 0x000c, 8) {
            if let Some(v) = decode_p1_dpi_record(&d0[0..4]) {
                stages.push(v);
            }
            if stage_count > 1 {
                if let Some(v) = decode_p1_dpi_record(&d0[4..8]) {
                    stages.push(v);
                }
            }
        }
        if stage_count > 2 {
            if let Some(d1) = p1_read_eeprom(dev, 0x0014, 8) {
                if let Some(v) = decode_p1_dpi_record(&d1[0..4]) {
                    stages.push(v);
                }
                if stage_count > 3 {
                    if let Some(v) = decode_p1_dpi_record(&d1[4..8]) {
                        stages.push(v);
                    }
                }
            }
        }
        if !stages.is_empty() {
            s.active_dpi_stage = s.active_dpi_stage.min(stages.len() - 1);
            s.dpi_stages = stages;
        }

        // DPI stage colors at 0x002c (4 bytes per stage: R, G, B, chk)
        let mut colors = Vec::with_capacity(s.dpi_stages.len());
        if let Some(c0) = p1_read_eeprom(dev, 0x002c, 8) {
            colors.push(decode_p1_dpi_color(&c0[0..4]).unwrap_or(DEFAULT_DPI_COLORS[0]));
            if s.dpi_stages.len() > 1 {
                colors.push(decode_p1_dpi_color(&c0[4..8]).unwrap_or(DEFAULT_DPI_COLORS[1]));
            }
        }
        if s.dpi_stages.len() > 2 {
            if let Some(c1) = p1_read_eeprom(dev, 0x0034, 8) {
                colors.push(decode_p1_dpi_color(&c1[0..4]).unwrap_or(DEFAULT_DPI_COLORS[2]));
                if s.dpi_stages.len() > 3 {
                    colors.push(decode_p1_dpi_color(&c1[4..8]).unwrap_or(DEFAULT_DPI_COLORS[3]));
                }
            }
        }
        while colors.len() < s.dpi_stages.len() {
            colors.push(DEFAULT_DPI_COLORS[colors.len() % DEFAULT_DPI_COLORS.len()]);
        }
        s.dpi_colors = colors;

        // Advanced row 0x00a9: debounce, motion sync, sleep, angle snap, ripple
        if let Some(adv) = p1_read_eeprom(dev, 0x00a9, 10) {
            if let Some(db) = parse_p1_pair(&adv[0..2]) {
                s.debounce_ms = db.min(20);
            }
            if let Some(ms) = parse_p1_pair(&adv[2..4]) {
                s.motion_sync = ms != 0;
            }
            if let Some(sl) = parse_p1_pair(&adv[4..6]) {
                s.sleep_timeout_secs = (sl as u16) * 10;
            }
            if let Some(ang) = parse_p1_pair(&adv[6..8]) {
                s.angle_snapping = ang != 0;
            }
            if let Some(rip) = parse_p1_pair(&adv[8..10]) {
                s.ripple_control = rip != 0;
            }
        }

        Some(s)
    }

    fn apply_setting(
        &self,
        dev: &HidDevice,
        cmd: &MouseSettingCommand,
        _wired: bool,
    ) -> Result<(), String> {
        match cmd {
            MouseSettingCommand::SetPollingRate(hz) => {
                let code = polling_hz_to_p1_code(*hz)
                    .ok_or_else(|| format!("Unsupported polling rate: {hz} Hz"))?;
                p1_write_eeprom(dev, 0x0000, &p1_pair(code))
            }
            MouseSettingCommand::SetDpiStages {
                stages,
                active_stage,
            } => {
                let count = stages.len().clamp(1, 4);
                let active = (*active_stage).min(count - 1);
                for (i, &dpi) in stages.iter().take(count).enumerate() {
                    let rec = encode_p1_dpi_record(dpi);
                    p1_write_eeprom(dev, 0x000c + (i as u16) * 4, &rec)?;
                }
                let mut sys_tail = [0u8; 4];
                sys_tail[0..2].copy_from_slice(&p1_pair(count as u8));
                sys_tail[2..4].copy_from_slice(&p1_pair(active as u8));
                p1_write_eeprom(dev, 0x0002, &sys_tail)
            }
            MouseSettingCommand::SetDpiColor { stage, rgb } => {
                if *stage >= 4 {
                    return Err(format!("DPI stage out of range: {stage}"));
                }
                let rec = encode_p1_dpi_color(*rgb);
                p1_write_eeprom(dev, 0x002c + (*stage as u16) * 4, &rec)
            }
            MouseSettingCommand::SetLod(mm) => {
                p1_write_eeprom(dev, 0x000a, &p1_pair((*mm).clamp(1, 2)))
            }
            MouseSettingCommand::SetDebounce(ms) => {
                let mut adv = p1_read_eeprom(dev, 0x00a9, 10)
                    .ok_or_else(|| "Failed to read 0x00a9".to_string())?;
                adv[0..2].copy_from_slice(&p1_pair((*ms).min(20)));
                p1_write_eeprom(dev, 0x00a9, &adv)
            }
            MouseSettingCommand::SetMotionSync(on) => {
                let mut adv = p1_read_eeprom(dev, 0x00a9, 10)
                    .ok_or_else(|| "Failed to read 0x00a9".to_string())?;
                adv[2..4].copy_from_slice(&p1_pair(u8::from(*on)));
                p1_write_eeprom(dev, 0x00a9, &adv)
            }
            MouseSettingCommand::SetSleepTimeout(secs) => {
                let mut adv = p1_read_eeprom(dev, 0x00a9, 10)
                    .ok_or_else(|| "Failed to read 0x00a9".to_string())?;
                let units = (*secs / 10).min(255) as u8;
                adv[4..6].copy_from_slice(&p1_pair(units));
                p1_write_eeprom(dev, 0x00a9, &adv)
            }
            MouseSettingCommand::SetAngleSnapping(on) => {
                let mut adv = p1_read_eeprom(dev, 0x00a9, 10)
                    .ok_or_else(|| "Failed to read 0x00a9".to_string())?;
                adv[6..8].copy_from_slice(&p1_pair(u8::from(*on)));
                p1_write_eeprom(dev, 0x00a9, &adv)
            }
            MouseSettingCommand::SetRippleControl(on) => {
                let mut adv = p1_read_eeprom(dev, 0x00a9, 10)
                    .ok_or_else(|| "Failed to read 0x00a9".to_string())?;
                adv[8..10].copy_from_slice(&p1_pair(u8::from(*on)));
                p1_write_eeprom(dev, 0x00a9, &adv)
            }
        }
    }
}

impl MouseProtocolAdapter for P2ProtocolAdapter {
    fn query_battery(&self, dev: &HidDevice, fallback_wired: bool) -> Option<BatteryReading> {
        let req = build_p2_battery_request(fallback_wired);
        if dev.write(&req).is_err() {
            return None;
        }
        thread::sleep(Duration::from_millis(RESPONSE_DELAY_MS));
        let mut resp = [0u8; 64];
        match dev.read_timeout(&mut resp, READ_TIMEOUT_MS) {
            Ok(n) if n >= 8 => parse_p2_battery_response(&resp[..n], fallback_wired),
            _ => None,
        }
    }
}

/// Discover supported ATK / VXE / VGN HID devices.
/// Wired PID devices are prioritized over wireless PID devices.
pub fn find_device(api: &HidApi) -> Option<DetectedDevice> {
    let mut wireless_candidate: Option<DetectedDevice> = None;

    for info in api.device_list() {
        for model in SUPPORTED_MODELS {
            if info.vendor_id() != model.vid {
                continue;
            }
            if info.usage_page() != model.usage_page || info.usage() != model.usage {
                continue;
            }
            if model.wired_pid == Some(info.product_id()) {
                return Some(DetectedDevice {
                    model,
                    path: info.path().to_owned(),
                    is_wired_pid: true,
                });
            }
            if info.product_id() == model.wireless_pid && wireless_candidate.is_none() {
                wireless_candidate = Some(DetectedDevice {
                    model,
                    path: info.path().to_owned(),
                    is_wired_pid: false,
                });
            }
        }
    }

    wireless_candidate
}

/// Poll the currently attached mouse once, preserving the previous battery
/// value if a wireless dongle is still detected while the mouse is sleeping.
/// When `read_settings` is true (initial connect or manual refresh), also reads
/// DPI, polling rate, LOD, and advanced sensor settings from EEPROM.
pub fn poll_once(api: &mut HidApi, prev: &MouseStatus, read_settings: bool) -> MouseStatus {
    let _ = api.refresh_devices();
    let Some(detected) = find_device(api) else {
        return MouseStatus {
            connected: false,
            model_name: None,
            protocol: None,
            max_polling_hz: 1000,
            battery_pct: None,
            wired: false,
            sleeping: false,
            settings_synced: false,
            settings: prev.settings.clone(),
        };
    };

    let mut next = MouseStatus {
        connected: true,
        model_name: Some(detected.model.name),
        protocol: Some(detected.model.protocol),
        max_polling_hz: detected.model.max_polling_hz,
        battery_pct: prev.battery_pct,
        wired: detected.is_wired_pid,
        sleeping: false,
        settings_synced: prev.settings_synced,
        settings: prev.settings.clone(),
    };

    let Ok(dev) = api.open_path(&detected.path) else {
        next.sleeping = true;
        return next;
    };

    let adapter = adapter_for(detected.model.protocol);
    match adapter.query_battery(&dev, detected.is_wired_pid) {
        Some(reading) => {
            next.wired = reading.wired;
            if let Some(pct) = reading.battery_pct {
                next.battery_pct = Some(pct);
            }
            next.sleeping = false;
            if read_settings || !prev.connected || !prev.settings_synced {
                if let Some(hw_settings) = adapter.query_settings(&dev) {
                    next.settings = hw_settings;
                    next.settings_synced = true;
                }
            }
        }
        None => {
            // Dongle/device detected, no reply -> assumed sleeping.
            // Keep last known battery value.
            next.sleeping = true;
        }
    }

    next
}

/// Send a setting update command to the detected mouse via its protocol adapter.
pub fn send_setting(api: &mut HidApi, cmd: &MouseSettingCommand) -> Result<(), String> {
    let _ = api.refresh_devices();
    let Some(detected) = find_device(api) else {
        return Err("No mouse connected".to_string());
    };
    let dev = api
        .open_path(&detected.path)
        .map_err(|e| format!("Failed to open HID device: {e}"))?;
    let adapter = adapter_for(detected.model.protocol);
    adapter.apply_setting(&dev, cmd, detected.is_wired_pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p1_packet_format_and_parse() {
        let req = build_p1_battery_request();
        assert_eq!(req.len(), 17);
        assert_eq!(req[0], 0x08);
        assert_eq!(req[1], 0x04);
        assert_eq!(req[16], 0x49);

        let mut resp = [0u8; 17];
        resp[6] = 85;
        resp[7] = 0;
        let parsed = parse_p1_battery_response(&resp, false).unwrap();
        assert_eq!(parsed.battery_pct, Some(85));
        assert!(!parsed.wired);

        resp[7] = 1;
        let parsed_wired = parse_p1_battery_response(&resp, false).unwrap();
        assert_eq!(parsed_wired.battery_pct, Some(85));
        assert!(parsed_wired.wired);
    }

    #[test]
    fn p2_packet_format_and_parse() {
        let req_wl = build_p2_battery_request(false);
        assert_eq!(req_wl.len(), 64);
        assert_eq!(req_wl[0], 0x08);
        assert_eq!(req_wl[1], 0x7D);
        assert_eq!(req_wl[2], 0x72);
        assert_eq!(req_wl[3], 0x02);
        assert_eq!(req_wl[5], 0x01);
        assert_eq!(req_wl[6], 0x07);
        assert_eq!(req_wl[7], 0x01);

        let req_wd = build_p2_battery_request(true);
        assert_eq!(req_wd[1], 0x7C);
        assert_eq!(req_wd[5], 0x00);

        let mut resp = [0u8; 64];
        resp[1] = 0x72;
        resp[5] = 0x07;
        resp[7] = 73;
        let parsed = parse_p2_battery_response(&resp, false).unwrap();
        assert_eq!(parsed.battery_pct, Some(73));
        assert!(!parsed.wired);

        let parsed_wired = parse_p2_battery_response(&resp, true).unwrap();
        assert_eq!(parsed_wired.battery_pct, None);
        assert!(parsed_wired.wired);
    }

    #[test]
    fn p1_dpi_and_polling_codecs() {
        assert_eq!(encode_p1_dpi_record(1000), [0x13, 0x13, 0x00, 0x2f]);
        assert_eq!(decode_p1_dpi_record(&[0x13, 0x13, 0x00, 0x2f]), Some(1000));
        assert_eq!(decode_p1_dpi_record(&[0x1f, 0x1f, 0x00, 0x17]), Some(1600));
        assert_eq!(decode_p1_dpi_record(&[0x3f, 0x3f, 0x00, 0xd7]), Some(3200));
        assert_eq!(decode_p1_dpi_record(&[0x13, 0x13, 0x00, 0x00]), None);
        assert_eq!(p1_pair(0x01), [0x01, 0x54]);
        assert_eq!(parse_p1_pair(&[0x04, 0x51]), Some(4));
        assert_eq!(polling_hz_to_p1_code(1000), Some(0x01));
        assert_eq!(p1_code_to_polling_hz(0x20), Some(4000));
        assert_eq!(encode_p1_dpi_color([0x00, 0x00, 0xFF]), [0x00, 0x00, 0xFF, 0x56]);
        assert_eq!(decode_p1_dpi_color(&[0xFF, 0x00, 0xFF, 0x57]), Some([0xFF, 0x00, 0xFF]));
        assert_eq!(decode_p1_dpi_color(&[0xFF, 0x00, 0xFF, 0x00]), None);
    }
}

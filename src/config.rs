use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Internal fixed retry interval (seconds) when disconnected, wired, or sleeping.
pub const RETRY_RATE_SECS: u64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ko,
    En,
    ZhCn,
    ZhTw,
    Ja,
    Ru,
    Es,
    Pt,
    De,
    Fr,
}

impl Language {
    pub const ALL: &'static [Language] = &[
        Language::Ko,
        Language::En,
        Language::ZhCn,
        Language::ZhTw,
        Language::Ja,
        Language::Ru,
        Language::Es,
        Language::Pt,
        Language::De,
        Language::Fr,
    ];

    pub fn label(self, active: Language) -> &'static str {
        match self {
            Language::Ko => "한국어",
            Language::En => "English",
            Language::ZhCn => {
                if active == Language::ZhCn {
                    "简体中文"
                } else {
                    "Chinese (Simplified)"
                }
            }
            Language::ZhTw => {
                if active == Language::ZhTw {
                    "繁體中文"
                } else {
                    "Chinese (Traditional)"
                }
            }
            Language::Ja => "日本語",
            Language::Ru => "Русский",
            Language::Es => "Español",
            Language::Pt => "Português",
            Language::De => "Deutsch",
            Language::Fr => "Français",
        }
    }
}

impl Default for Language {
    fn default() -> Self {
        Self::Ko
    }
}

pub fn battery_color_rgb(wired: bool, battery_pct: Option<u8>) -> [u8; 3] {
    if wired {
        [0x38, 0xBD, 0xF8] // Blue (wired)
    } else {
        match battery_pct {
            Some(0..=29) => [0xF8, 0x71, 0x71],   // Red (0~25)
            Some(30..=54) => [0xFA, 0xCC, 0x15],  // Yellow (30~50)
            Some(55..=100) => [0x4A, 0xDE, 0x80], // Green (55~100)
            _ => [0x9E, 0x9E, 0x9E],              // Unknown / disconnected
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub language: Language,
    pub icon_bold: bool,
    pub poll_rate_secs: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: Language::Ko,
            icon_bold: false,
            poll_rate_secs: 60,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(appdata).join("ATK_Helper").join("config.toml"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut cfg: Self = toml::from_str(&raw).unwrap_or_default();
        cfg.sanitize();
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = Self::config_path() else {
            return Err("APPDATA environment variable not found".to_string());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
        }
        let mut copy = self.clone();
        copy.sanitize();
        let content =
            toml::to_string_pretty(&copy).map_err(|e| format!("Failed to serialize config: {e}"))?;
        fs::write(&path, content).map_err(|e| format!("Failed to write config: {e}"))
    }

    pub fn sanitize(&mut self) {
        self.poll_rate_secs = self.poll_rate_secs.clamp(1, 3600);
    }
}

// ---------------------------------------------------------------------------
// Windows Startup Registry (HKCU\Software\Microsoft\Windows\CurrentVersion\Run)
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod autostart_win {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey,
        RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "ATK_Helper";

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub fn is_enabled() -> bool {
        let subkey = to_wide_null(RUN_SUBKEY);
        let value = to_wide_null(VALUE_NAME);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut hkey,
            ) != ERROR_SUCCESS
            {
                return false;
            }
            let status = RegQueryValueExW(
                hkey,
                value.as_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            RegCloseKey(hkey);
            status == ERROR_SUCCESS
        }
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let subkey = to_wide_null(RUN_SUBKEY);
        let value = to_wide_null(VALUE_NAME);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            let open_res = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            );
            if open_res != ERROR_SUCCESS {
                return Err(format!("RegOpenKeyExW failed: {open_res}"));
            }

            let res = if enable {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("Failed to resolve current_exe: {e}"))?;
                let exe_str = exe.to_string_lossy();
                let data_str = if exe_str.contains(' ') {
                    format!("\"{exe_str}\"")
                } else {
                    exe_str.into_owned()
                };
                let wide_data = to_wide_null(&data_str);
                let byte_len = (wide_data.len() * std::mem::size_of::<u16>()) as u32;
                let status = RegSetValueExW(
                    hkey,
                    value.as_ptr(),
                    0,
                    REG_SZ,
                    wide_data.as_ptr() as *const u8,
                    byte_len,
                );
                if status == ERROR_SUCCESS {
                    Ok(())
                } else {
                    Err(format!("RegSetValueExW failed: {status}"))
                }
            } else {
                let status = RegDeleteValueW(hkey, value.as_ptr());
                // ERROR_FILE_NOT_FOUND (2) is fine when disabling
                if status == ERROR_SUCCESS || status == 2 {
                    Ok(())
                } else {
                    Err(format!("RegDeleteValueW failed: {status}"))
                }
            };

            RegCloseKey(hkey);
            res
        }
    }
}

pub fn is_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        autostart_win::is_enabled()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn set_autostart_enabled(enable: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        autostart_win::set_enabled(enable)
    }
    #[cfg(not(windows))]
    {
        let _ = enable;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_color_ranges() {
        assert_eq!(battery_color_rgb(true, Some(10)), [0x38, 0xBD, 0xF8]);
        assert_eq!(battery_color_rgb(false, Some(25)), [0xF8, 0x71, 0x71]);
        assert_eq!(battery_color_rgb(false, Some(30)), [0xFA, 0xCC, 0x15]);
        assert_eq!(battery_color_rgb(false, Some(50)), [0xFA, 0xCC, 0x15]);
        assert_eq!(battery_color_rgb(false, Some(55)), [0x4A, 0xDE, 0x80]);
        assert_eq!(battery_color_rgb(false, Some(100)), [0x4A, 0xDE, 0x80]);
    }

    #[test]
    fn config_toml_roundtrip() {
        let cfg = AppConfig {
            language: Language::En,
            icon_bold: true,
            poll_rate_secs: 30,
        };
        let s = toml::to_string(&cfg).unwrap();
        let decoded: AppConfig = toml::from_str(&s).unwrap();
        assert_eq!(cfg, decoded);
    }
}

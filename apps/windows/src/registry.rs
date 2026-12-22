// Dokey for Windows - the settings in the registry (HKCU\Software\Dokey).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::ptr::{null, null_mut};

use dokey_core::{InputMethod, Language};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, MAX_PATH};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_QWORD, REG_SZ,
};

use crate::settings::{Hotkey, Settings};
use crate::util::{from_wide, ui_korean, wide};

const KEY: &str = "Software\\Dokey";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "Dokey";

/// An open registry key, closed on drop.
struct Key(HKEY);

impl Key {
    fn open(path: &str) -> Option<Key> {
        let mut key: HKEY = null_mut();
        // SAFETY: valid NUL-terminated path and out pointer.
        let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(path).as_ptr(), 0, KEY_READ, &mut key) };
        (status == ERROR_SUCCESS).then_some(Key(key))
    }

    fn create(path: &str) -> Option<Key> {
        let mut key: HKEY = null_mut();
        // SAFETY: valid NUL-terminated path and out pointer; the optional arguments are null.
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
                0,
                null(),
                0,
                KEY_WRITE,
                null(),
                &mut key,
                null_mut(),
            )
        };
        (status == ERROR_SUCCESS).then_some(Key(key))
    }

    /// The raw bytes of a value of the wanted type.
    fn read(&self, name: &str, wanted: u32) -> Option<Vec<u8>> {
        let name = wide(name);
        let (mut size, mut kind) = (0u32, 0u32);
        // SAFETY: a null data pointer asks for the size only.
        let status = unsafe { RegQueryValueExW(self.0, name.as_ptr(), null(), &mut kind, null_mut(), &mut size) };
        if status != ERROR_SUCCESS || kind != wanted {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        // SAFETY: `data` holds `size` bytes.
        let status =
            unsafe { RegQueryValueExW(self.0, name.as_ptr(), null(), &mut kind, data.as_mut_ptr(), &mut size) };
        if status != ERROR_SUCCESS || kind != wanted {
            return None;
        }
        data.truncate(size as usize);
        Some(data)
    }

    fn read_u32(&self, name: &str, fallback: u32) -> u32 {
        match self.read(name, REG_DWORD).as_deref() {
            Some(&[a, b, c, d]) => u32::from_le_bytes([a, b, c, d]),
            _ => fallback,
        }
    }

    fn read_bool(&self, name: &str, fallback: bool) -> bool {
        self.read_u32(name, fallback as u32) != 0
    }

    fn read_u64(&self, name: &str, fallback: u64) -> u64 {
        match self.read(name, REG_QWORD).map(<[u8; 8]>::try_from) {
            Some(Ok(bytes)) => u64::from_le_bytes(bytes),
            _ => fallback,
        }
    }

    fn read_string(&self, name: &str) -> Option<String> {
        let data = self.read(name, REG_SZ)?;
        let units: Vec<u16> = data.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        Some(from_wide(&units))
    }

    fn write(&self, name: &str, kind: u32, data: &[u8]) {
        // SAFETY: `data` is valid for `data.len()` bytes.
        unsafe { RegSetValueExW(self.0, wide(name).as_ptr(), 0, kind, data.as_ptr(), data.len() as u32) };
    }

    fn write_u32(&self, name: &str, value: u32) {
        self.write(name, REG_DWORD, &value.to_le_bytes());
    }

    fn write_u64(&self, name: &str, value: u64) {
        self.write(name, REG_QWORD, &value.to_le_bytes());
    }

    fn write_string(&self, name: &str, value: &str) {
        let bytes: Vec<u8> = wide(value).iter().flat_map(|unit| unit.to_le_bytes()).collect();
        self.write(name, REG_SZ, &bytes);
    }

    fn delete(&self, name: &str) {
        // SAFETY: valid key and NUL-terminated name.
        unsafe { RegDeleteValueW(self.0, wide(name).as_ptr()) };
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key was opened by this type and is closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

fn registry_path() -> String {
    // Tests and side-by-side builds can keep their settings apart.
    std::env::var("DOKEY_REGISTRY_KEY").ok().filter(|path| !path.is_empty()).unwrap_or_else(|| KEY.to_string())
}

/// The settings in the registry, or the defaults for what is missing.
pub fn load() -> Settings {
    // Until the user picks a language, follow the display language.
    let language = if ui_korean() { Language::Korean } else { Language::Vietnamese };
    let mut s = Settings { language, ..Settings::default() };
    let Some(key) = Key::open(&registry_path()) else {
        return s;
    };
    s.vietnamese = key.read_bool("Vietnamese", s.vietnamese);
    s.method = if key.read_u32("Method", 0) == 1 { InputMethod::Vni } else { InputMethod::Telex };
    s.check_spelling = key.read_bool("CheckSpelling", s.check_spelling);
    s.modern_tone = key.read_bool("ModernTone", s.modern_tone);
    s.hotkey = if key.read_u32("Hotkey", 0) == 1 { Hotkey::AltZ } else { Hotkey::CtrlShift };
    s.chromium_pause_ms = key.read_u32("ChromiumPauseMs", s.chromium_pause_ms).min(100);
    s.language = match key.read_u32("Language", s.language as u32) {
        1 => Language::Korean,
        _ => Language::Vietnamese,
    };
    s.quick_telex = key.read_bool("QuickTelex", s.quick_telex);
    s.esc_undo = key.read_bool("EscUndo", s.esc_undo);
    s.debug_log = key.read_bool("DebugLog", false);
    s.selection_guard = (key.read_u32("SelectionGuard", s.selection_guard as u32) & 0xFFFF) as u16;
    s.macros_enabled = key.read_bool("MacrosEnabled", s.macros_enabled);
    if let Some(macros) = key.read_string("Macros") {
        s.macros = macros;
    }
    s.excluded_apps = key
        .read_string("ExcludedApps")
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    s.auto_check_updates = key.read_bool("AutoCheckUpdates", s.auto_check_updates);
    s.skipped_version = key.read_string("SkippedVersion").unwrap_or_default();
    s.last_update_check = key.read_u64("LastUpdateCheck", 0);
    s
}

pub fn save(s: &Settings) {
    let Some(key) = Key::create(&registry_path()) else {
        return;
    };
    key.write_u32("Vietnamese", s.vietnamese as u32);
    key.write_u32("Method", (s.method == InputMethod::Vni) as u32);
    key.write_u32("CheckSpelling", s.check_spelling as u32);
    key.write_u32("ModernTone", s.modern_tone as u32);
    key.write_u32("Hotkey", s.hotkey as u32);
    key.write_u32("ChromiumPauseMs", s.chromium_pause_ms);
    key.write_u32("Language", (s.language == Language::Korean) as u32);
    key.write_u32("QuickTelex", s.quick_telex as u32);
    key.write_u32("EscUndo", s.esc_undo as u32);
    key.write_u32("MacrosEnabled", s.macros_enabled as u32);
    key.write_string("Macros", &s.macros);
    let apps: String = s.excluded_apps.iter().map(|app| format!("{app}\n")).collect();
    key.write_string("ExcludedApps", &apps);
    key.write_u32("AutoCheckUpdates", s.auto_check_updates as u32);
    key.write_string("SkippedVersion", &s.skipped_version);
    key.write_u64("LastUpdateCheck", s.last_update_check);
}

// ---- start with Windows ---------------------------------------------------------

pub fn is_startup_enabled() -> bool {
    Key::open(RUN_KEY).is_some_and(|key| key.read(RUN_VALUE, REG_SZ).is_some())
}

pub fn set_startup_enabled(enabled: bool) {
    let Some(key) = Key::create(RUN_KEY) else {
        return;
    };
    if !enabled {
        key.delete(RUN_VALUE);
        return;
    }
    let mut path = [0u16; MAX_PATH as usize];
    // SAFETY: the buffer holds MAX_PATH units.
    let length = unsafe { GetModuleFileNameW(null_mut(), path.as_mut_ptr(), MAX_PATH) };
    if length > 0 && length < MAX_PATH {
        // Start in the tray, no panel.
        key.write_string(RUN_VALUE, &format!("\"{}\" --background", from_wide(&path)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_round_trip() {
        // A key of its own: never the user's real settings.
        let path = format!("Software\\Dokey-test-{}", std::process::id());
        std::env::set_var("DOKEY_REGISTRY_KEY", &path);
        let s = Settings {
            vietnamese: false,
            language: Language::Korean,
            method: InputMethod::Vni,
            modern_tone: false,
            hotkey: Hotkey::AltZ,
            chromium_pause_ms: 30,
            quick_telex: true,
            esc_undo: true,
            macros: "vn = Việt Nam\n😀 = cười\n".to_string(),
            excluded_apps: vec!["zalo.exe".into(), "code.exe".into()],
            skipped_version: "9.9.9".into(),
            last_update_check: 1_800_000_000_123,
            ..Settings::default()
        };
        save(&s);
        let loaded = load();
        std::env::remove_var("DOKEY_REGISTRY_KEY");
        // SAFETY: deletes only the key this test created.
        unsafe {
            windows_sys::Win32::System::Registry::RegDeleteKeyW(HKEY_CURRENT_USER, wide(&path).as_ptr());
        }
        assert_eq!(loaded, s);
    }
}

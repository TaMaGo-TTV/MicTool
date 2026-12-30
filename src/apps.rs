//! Welche Programme laufen gerade? Für Profile, die sich nach dem Spiel oder OBS richten.

use std::collections::{BTreeSet, HashMap, HashSet};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM};
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible};

fn processes() -> HashMap<u32, String> {
    let mut out = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..std::mem::zeroed() };
        let mut more = Process32FirstW(snap, &mut e);
        while more != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            out.insert(e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase());
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    out
}

/// Dateinamen aller laufenden Programme in Kleinbuchstaben
pub fn running() -> HashSet<String> {
    processes().into_values().collect()
}

/// Nur Programme mit sichtbarem Fenster, zum Auswählen
pub fn with_window() -> Vec<String> {
    unsafe extern "system" fn each(w: HWND, out: LPARAM) -> i32 {
        unsafe {
            if IsWindowVisible(w) != 0 && GetWindowTextLengthW(w) > 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(w, &mut pid);
                (*(out as *mut Vec<u32>)).push(pid);
            }
        }
        1
    }
    let mut pids: Vec<u32> = vec![];
    unsafe { EnumWindows(Some(each), &mut pids as *mut _ as LPARAM) };
    let all = processes();
    // Gehört zu Windows und läuft immer
    let boring = ["explorer.exe", "applicationframehost.exe", "textinputhost.exe", "systemsettings.exe", "mictool.exe", "shellexperiencehost.exe"];
    let names: BTreeSet<_> = pids.iter().filter_map(|p| all.get(p)).filter(|n| !boring.contains(&n.as_str())).cloned().collect();
    names.into_iter().collect()
}

/// "obs64.exe" -> "obs64"
pub fn title(exe: &str) -> &str {
    exe.strip_suffix(".exe").unwrap_or(exe)
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_itself() {
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(super::running().contains(&me));
        super::with_window();
    }
}

//! Welche Programme laufen gerade? Für Profile, die sich nach dem Spiel oder OBS richten.

use std::collections::{BTreeSet, HashMap, HashSet};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM};
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible};

/// Alle Prozesse: Nummer, Dateiname in Kleinbuchstaben und Nummer des Elternprozesses
fn processes() -> HashMap<u32, (String, u32)> {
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
            out.insert(e.th32ProcessID, (String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase(), e.th32ParentProcessID));
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    out
}

/// Dateinamen aller laufenden Programme in Kleinbuchstaben
pub fn running() -> HashSet<String> {
    processes().into_values().map(|p| p.0).collect()
}

const CHATS: [&str; 6] = ["discord.exe", "discordptb.exe", "discordcanary.exe", "vesktop.exe", "ts3client_win64.exe", "teamspeak.exe"];

/// Oberster Prozess von Discord oder TeamSpeak, seine Kinder gehören dazu
pub fn voice_chat() -> Option<u32> {
    root_of(&processes(), &CHATS)
}

fn root_of(all: &HashMap<u32, (String, u32)>, names: &[&str]) -> Option<u32> {
    names.iter().find_map(|n| {
        let own = |pid: &u32| all.get(pid).is_some_and(|p| p.0 == *n);
        all.iter().filter(|(pid, p)| own(pid) && !own(&p.1)).map(|(pid, _)| *pid).min()
    })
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
    let names: BTreeSet<_> = pids.iter().filter_map(|p| all.get(p)).map(|p| &p.0).filter(|n| !boring.contains(&n.as_str())).cloned().collect();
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

    #[test]
    fn finds_the_top_process_of_a_chat() {
        let all = [(4, "explorer.exe", 1), (9, "discord.exe", 20), (20, "discord.exe", 4), (30, "discord.exe", 20), (5, "teamspeak.exe", 4)];
        let mut all: std::collections::HashMap<_, _> = all.into_iter().map(|(p, n, e)| (p, (n.to_string(), e))).collect();
        assert_eq!(super::root_of(&all, &super::CHATS), Some(20));
        all.retain(|_, p| p.0 != "discord.exe");
        assert_eq!(super::root_of(&all, &super::CHATS), Some(5));
        all.remove(&5);
        assert_eq!(super::root_of(&all, &super::CHATS), None);
    }
}

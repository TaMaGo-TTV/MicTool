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

/// Welche der gefundenen Programme aufgenommen werden. Zu jedem gehören seine Kinder.
pub fn to_record(found: &HashSet<u32>, skip_chat: bool) -> HashSet<u32> {
    choose(&processes(), found, std::process::id(), if skip_chat { &CHATS } else { &[] })
}

fn choose(all: &HashMap<u32, (String, u32)>, found: &HashSet<u32>, me: u32, skip: &[&str]) -> HashSet<u32> {
    // Der Prozess und alle über ihm. Nummern werden wiederverwendet, daher die Grenze gegen Kreise.
    let line = |pid: u32| std::iter::successors(Some(pid), |p| all.get(p).map(|e| e.1).filter(|e| *e != 0)).take(32);
    let banned = |pid: u32| pid == me || all.get(&pid).is_some_and(|p| skip.contains(&p.0.as_str()));
    // Wer über MicTool oder dem Chat steht, brächte sie mit
    let above: HashSet<u32> = all.keys().filter(|p| banned(**p)).flat_map(|p| line(*p)).collect();
    let good: HashSet<u32> = found.iter().copied().filter(|p| !above.contains(p) && !line(*p).any(banned)).collect();
    // Kinder eines ohnehin aufgenommenen Programms wären doppelt
    good.iter().copied().filter(|p| !line(*p).skip(1).any(|e| good.contains(&e))).collect()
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
        // 40 ist der Browser, 41 sein Kind, 7 MicTool, 8 dessen Kind
        for (p, n, e) in [(20, "discord.exe", 4), (30, "discord.exe", 20), (40, "browser.exe", 4), (41, "browser.exe", 40), (7, "mictool.exe", 4), (8, "hilfe.exe", 7)] {
            all.insert(p, (n.to_string(), e));
        }
        let pick = |f: &[u32], skip: &[&str]| {
            let mut v: Vec<_> = super::choose(&all, &f.iter().copied().collect(), 7, skip).into_iter().collect();
            v.sort();
            v
        };
        assert_eq!(pick(&[4, 5, 7, 8, 30, 40, 41], &super::CHATS), [40], "ohne Chats, MicTool und alles darüber");
        assert_eq!(pick(&[7, 30, 41], &[]), [30, 41]);
        all.remove(&20);
        all.remove(&30);
        all.remove(&5);
        assert_eq!(super::root_of(&all, &super::CHATS), None);
    }
}

use std::fs;
use std::path::Path;

const SUPPORTED_GAME_EXES: &[&str] = &[
    "umamusumeprettyderby.exe",
    "umamusumeprettyderby.exe._",
];

const ANTICHEAT_SIGNATURES: &[&str] = &[
    "easyanticheat",
    "battleye",
    "beservice",
    "gameguard",
    "nprotect",
    "xhunter",
    "ace-base",
    "crackproof",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoexistingMods {
    pub hachimi_present: bool,
    pub horseact_present: bool,
}

pub fn is_supported_game_exe_name(file_name: &str) -> bool {
    let lower = file_name.trim().to_ascii_lowercase();
    SUPPORTED_GAME_EXES.iter().any(|&exe| lower == exe)
}

pub fn is_supported_game_exe_path(exe_path: &Path) -> bool {
    exe_path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(is_supported_game_exe_name)
}

/// Scans the top-level game directory for unexpected anti-cheat binaries or folders.
/// Returns the matched entry name if found so Howa can fail-safe abort.
pub fn detect_unexpected_anticheat_in_dir(game_dir: &Path) -> Option<String> {
    let entries = fs::read_dir(game_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if ANTICHEAT_SIGNATURES.iter().any(|sig| lower.contains(sig)) {
            return Some(name);
        }
    }
    None
}

#[cfg(windows)]
pub fn detect_coexisting_mods(game_dir: &Path) -> CoexistingMods {
    use widestring::U16CString;
    use windows::core::PCWSTR;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;

    fn has_module(name: &str) -> bool {
        let Ok(cstr) = U16CString::from_str(name) else {
            return false;
        };
        unsafe { GetModuleHandleW(PCWSTR(cstr.as_ptr())).is_ok_and(|h| !h.is_invalid()) }
    }

    let horseact_present = has_module("horseACT.dll");
    let hachimi_by_dll = has_module("hachimi.dll");
    let hachimi_by_cellar = game_dir.join("UmamusumePrettyDerby.exe._").exists();
    let hachimi_by_winhttp = game_dir.join("winhttp.dll").exists() && has_module("winhttp.dll");

    CoexistingMods {
        hachimi_present: hachimi_by_dll || hachimi_by_cellar || hachimi_by_winhttp,
        horseact_present,
    }
}

#[cfg(not(windows))]
pub fn detect_coexisting_mods(game_dir: &Path) -> CoexistingMods {
    CoexistingMods {
        hachimi_present: game_dir.join("UmamusumePrettyDerby.exe._").exists()
            || game_dir.join("winhttp.dll").exists(),
        horseact_present: false,
    }
}

use howa::bootstrap::host_guard::{
    detect_unexpected_anticheat_in_dir, is_supported_game_exe_name, is_supported_game_exe_path,
};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("howa_guard_test_{name}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn recognizes_supported_game_executables_case_insensitively() {
    assert!(is_supported_game_exe_name("UmamusumePrettyDerby.exe"));
    assert!(is_supported_game_exe_name("umamusumeprettyderby.exe._"));
    assert!(is_supported_game_exe_path(&PathBuf::from(
        r"D:\Steam\steamapps\common\UmamusumePrettyDerby\UmamusumePrettyDerby.exe"
    )));

    assert!(!is_supported_game_exe_name("UmaHowa.exe"));
    assert!(!is_supported_game_exe_name("explorer.exe"));
}

#[test]
fn canary_detects_unexpected_anticheat_entries() {
    let clean_dir = temp_dir("clean");
    fs::write(clean_dir.join("GameAssembly.dll"), b"").unwrap();
    fs::write(clean_dir.join("UnityPlayer.dll"), b"").unwrap();
    assert_eq!(detect_unexpected_anticheat_in_dir(&clean_dir), None);

    let ac_dir = temp_dir("with_eac");
    fs::create_dir_all(ac_dir.join("EasyAntiCheat")).unwrap();
    assert_eq!(
        detect_unexpected_anticheat_in_dir(&ac_dir),
        Some("EasyAntiCheat".to_string())
    );

    let _ = fs::remove_dir_all(&clean_dir);
    let _ = fs::remove_dir_all(&ac_dir);
}

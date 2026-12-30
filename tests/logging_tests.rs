use howa::logging::{LogLevel, Logger, rotated_path};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("howa_log_test_{name}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn logger_writes_and_rotates_when_exceeding_max_bytes() {
    let dir = temp_dir("rotate");
    let log_path = dir.join("howa").join("howa.log");
    let logger = Logger::new(log_path.clone(), 1024, true);

    let payload = "x".repeat(300);
    for _ in 0..8 {
        logger.log(LogLevel::Info, "test", &payload);
    }

    let backup = rotated_path(&log_path);
    assert!(log_path.exists());
    assert!(backup.exists());

    let content = fs::read_to_string(&log_path).unwrap();
    assert!(content.contains("[INFO] [test]"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn disabled_logger_does_not_create_files() {
    let dir = temp_dir("disabled");
    let log_path = dir.join("howa").join("howa.log");
    let logger = Logger::new(log_path.clone(), 1024, false);

    logger.log(LogLevel::Warn, "test", "should not appear");
    assert!(!log_path.exists());

    let _ = fs::remove_dir_all(&dir);
}

use howa::pipeline::atomic_file::AtomicFileSink;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("howa_atomic_{name}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn atomic_sink_never_exposes_truncated_json_under_concurrent_reads() {
    let dir = temp_dir("stress");
    let target = dir.join("Team trials").join("TT-atomic.json");
    let sink = AtomicFileSink::new(target.clone());

    let initial = br#"{"round":0,"data":"init"}"#;
    sink.write_bytes(initial).unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let stop_reader = Arc::clone(&stop);
    let reader_target = target.clone();

    let reader = std::thread::spawn(move || {
        let mut successful_parses = 0usize;
        while !stop_reader.load(Ordering::Acquire) {
            match fs::read(&reader_target) {
                Ok(bytes) => {
                    let parsed: Value = serde_json::from_slice(&bytes)
                        .expect("successful open must always yield valid complete JSON");
                    assert!(parsed.get("round").is_some());
                    successful_parses += 1;
                }
                Err(_) => {
                    // Transient sharing/not-found during Windows ReplaceFileW is expected
                }
            }
        }
        successful_parses
    });

    for round in 1..=25 {
        let payload = format!(r#"{{"round":{round},"blob":"{}"}}"#, "a".repeat(8192));
        sink.write_bytes(payload.as_bytes()).unwrap();
    }

    stop.store(true, Ordering::Release);
    let parses = reader.join().unwrap();
    assert!(parses > 0);

    let _ = fs::remove_dir_all(&dir);
}

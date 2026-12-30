use chrono::Local;
use howa::pipeline::worker::CapturePipeline;
use howa::pipeline::{CaptureEvent, PipelineConfig, RawTrainedChara};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("howa_worker_{name}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn worker_processes_cache_before_team_trials_in_fifo_order() {
    let out_dir = temp_dir("fifo");
    let mut pipeline = CapturePipeline::spawn(PipelineConfig {
        output_dir: out_dir.clone(),
        enrich_trained_chara: true,
        status_path: None,
    });

    pipeline.try_send(CaptureEvent::TrainedCharaBatch {
        source: "WorkTrainedCharaData.UpdateAll",
        skipped: 0,
        entries: vec![RawTrainedChara {
            viewer_id: 777888,
            trained_chara_id: 501,
            value: json!({
                "trained_chara_id": 501,
                "viewer_id": 777888,
                "support_card_list": [{ "support_card_id": 30100, "limit_break_count": 3 }],
                "factor_info_array": [{ "factor_id": 1001 }]
            }),
        }],
    });

    pipeline.try_send(CaptureEvent::TeamTrials {
        captured_at: Local::now(),
        payload: json!({
            "viewer_id": 777888,
            "race_start_params_array": [{
                "round": 1,
                "race_horse_data_array": [{
                    "viewer_id": 777888,
                    "trained_chara_id": 501,
                    "card_id": 100101,
                    "skill_array": []
                }]
            }],
            "race_result_array": [{
                "round": 1,
                "race_scenario": "BASE64_SCENARIO"
            }]
        }),
    });

    pipeline.shutdown_and_join();

    let tt_dir = out_dir.join("Team trials");
    let files: Vec<PathBuf> = fs::read_dir(&tt_dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    assert_eq!(files.len(), 1);

    let file_name = files[0].file_name().unwrap().to_string_lossy().to_string();
    assert!(file_name.starts_with("TT-") && file_name.ends_with(".json"));

    let raw = fs::read_to_string(&files[0]).unwrap();
    assert!(!raw.contains("777888"));
    assert!(!raw.contains("viewer_id"));

    let parsed: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed["horseACT_version"], "1.1.7");
    assert_eq!(parsed["howa_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        parsed["race_start_params_array"][0]["race_horse_data_array"][0]["trained_chara_data"]["supportCardArray"]
            [0]["supportCardId"],
        30100
    );

    let _ = fs::remove_dir_all(&out_dir);
}

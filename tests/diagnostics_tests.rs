use chrono::Local;
use howa::diagnostics::{
    CoexistenceStatus, RuntimeState, STATUS_SCHEMA_VERSION, StatusSnapshot, compute_runtime_state,
    current_timestamp, default_status_path, write_status_snapshot,
};
use howa::pipeline::worker::CapturePipeline;
use howa::pipeline::{CaptureEvent, PipelineConfig};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("howa_diag_{name}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn compute_runtime_state_detects_active_disabled_and_degraded_modules() {
    let empty = BTreeMap::new();
    assert_eq!(
        compute_runtime_state(&empty),
        (
            RuntimeState::Degraded,
            Some("no_modules_installed".to_string())
        )
    );

    let mut disabled = BTreeMap::new();
    disabled.insert("trained_chara_cache".to_string(), "disabled".to_string());
    disabled.insert("team_trials".to_string(), "disabled".to_string());
    assert_eq!(
        compute_runtime_state(&disabled),
        (RuntimeState::Disabled, None)
    );

    let mut modules = BTreeMap::new();
    modules.insert("trained_chara_cache".to_string(), "active".to_string());
    modules.insert("team_trials".to_string(), "active".to_string());
    assert_eq!(
        compute_runtime_state(&modules),
        (RuntimeState::Active, None)
    );

    modules.insert("team_trials".to_string(), "missing".to_string());
    let (state, reason) = compute_runtime_state(&modules);
    assert_eq!(state, RuntimeState::Degraded);
    assert_eq!(reason.as_deref(), Some("team_trials=missing"));
}

#[test]
fn write_status_snapshot_persists_valid_pii_free_json() {
    let game_dir = temp_dir("snapshot");
    let status_path = default_status_path(&game_dir);

    let mut modules = BTreeMap::new();
    modules.insert("trained_chara_cache".to_string(), "active".to_string());
    modules.insert("team_trials".to_string(), "active".to_string());

    let snapshot = StatusSnapshot {
        schema_version: STATUS_SCHEMA_VERSION,
        howa_version: env!("CARGO_PKG_VERSION").to_string(),
        state: RuntimeState::Active,
        proxy_mode: true,
        host_process: "UmamusumePrettyDerby.exe".to_string(),
        updated_at: current_timestamp(),
        symbol_tier: Some("DirectExport".to_string()),
        resolved_symbols: 234,
        coexistence: CoexistenceStatus {
            hachimi: true,
            horse_act: false,
        },
        modules,
        captures_count: 0,
        last_capture_at: None,
        degraded_reason: None,
    };

    write_status_snapshot(&status_path, &snapshot).unwrap();

    let raw = fs::read_to_string(&status_path).unwrap();
    assert!(!raw.contains("viewer_id"));
    let parsed: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed["schema_version"], 1);
    assert_eq!(parsed["state"], "active");
    assert_eq!(parsed["symbol_tier"], "DirectExport");
    assert_eq!(parsed["resolved_symbols"], 234);
    assert_eq!(parsed["coexistence"]["hachimi"], true);

    let _ = fs::remove_dir_all(&game_dir);
}

#[test]
fn pipeline_updates_status_snapshot_after_team_trials_capture() {
    let root = temp_dir("pipeline_status");
    let out_dir = root.join("captures");
    let status_path = default_status_path(&root);

    let mut pipeline = CapturePipeline::spawn(PipelineConfig {
        output_dir: out_dir,
        enrich_trained_chara: false,
        status_path: Some(status_path.clone()),
    });

    let mut modules = BTreeMap::new();
    modules.insert("team_trials".to_string(), "active".to_string());

    pipeline.try_send(CaptureEvent::UpdateStatus(Box::new(StatusSnapshot {
        schema_version: STATUS_SCHEMA_VERSION,
        howa_version: env!("CARGO_PKG_VERSION").to_string(),
        state: RuntimeState::Active,
        proxy_mode: true,
        host_process: "UmamusumePrettyDerby.exe".to_string(),
        updated_at: current_timestamp(),
        symbol_tier: Some("DirectExport".to_string()),
        resolved_symbols: 234,
        coexistence: CoexistenceStatus::default(),
        modules,
        captures_count: 0,
        last_capture_at: None,
        degraded_reason: None,
    })));

    pipeline.try_send(CaptureEvent::TeamTrials {
        captured_at: Local::now(),
        payload: json!({
            "viewer_id": 999999,
            "race_start_params_array": [],
            "race_result_array": []
        }),
    });

    pipeline.shutdown_and_join();

    let raw = fs::read_to_string(&status_path).unwrap();
    assert!(!raw.contains("999999"));
    assert!(!raw.contains("viewer_id"));

    let parsed: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed["captures_count"], 1);
    assert!(parsed["last_capture_at"].is_string());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn pipeline_does_not_create_status_file_when_diagnostics_disabled() {
    let root = temp_dir("diag_disabled");
    let out_dir = root.join("captures");
    let status_path = default_status_path(&root);

    let mut pipeline = CapturePipeline::spawn(PipelineConfig {
        output_dir: out_dir,
        enrich_trained_chara: false,
        status_path: None,
    });

    let mut modules = BTreeMap::new();
    modules.insert("team_trials".to_string(), "active".to_string());

    pipeline.try_send(CaptureEvent::UpdateStatus(Box::new(StatusSnapshot {
        schema_version: STATUS_SCHEMA_VERSION,
        howa_version: env!("CARGO_PKG_VERSION").to_string(),
        state: RuntimeState::Active,
        proxy_mode: true,
        host_process: "UmamusumePrettyDerby.exe".to_string(),
        updated_at: current_timestamp(),
        symbol_tier: Some("DirectExport".to_string()),
        resolved_symbols: 234,
        coexistence: CoexistenceStatus::default(),
        modules,
        captures_count: 0,
        last_capture_at: None,
        degraded_reason: None,
    })));

    pipeline.try_send(CaptureEvent::TeamTrials {
        captured_at: Local::now(),
        payload: json!({
            "race_start_params_array": [],
            "race_result_array": []
        }),
    });

    pipeline.shutdown_and_join();

    assert!(!status_path.exists());
    let _ = fs::remove_dir_all(&root);
}

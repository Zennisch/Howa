use crate::pipeline::atomic_file::AtomicFileSink;
use chrono::{DateTime, Local, SecondsFormat};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

pub const STATUS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeState {
    Initializing,
    Active,
    Degraded,
    Disabled,
    Aborted,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoexistenceStatus {
    pub hachimi: bool,
    pub horse_act: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusSnapshot {
    pub schema_version: u32,
    pub howa_version: String,
    pub state: RuntimeState,
    pub proxy_mode: bool,
    pub host_process: String,
    pub updated_at: String,
    pub symbol_tier: Option<String>,
    pub resolved_symbols: usize,
    pub coexistence: CoexistenceStatus,
    pub modules: BTreeMap<String, String>,
    pub captures_count: u64,
    pub last_capture_at: Option<String>,
    pub degraded_reason: Option<String>,
}

pub fn default_status_path(game_dir: &Path) -> PathBuf {
    game_dir.join("howa").join("status.json")
}

pub fn format_timestamp(dt: DateTime<Local>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Millis, false)
}

pub fn current_timestamp() -> String {
    format_timestamp(Local::now())
}

/// Computes overall runtime state and a concise `degraded_reason` from module statuses.
pub fn compute_runtime_state(modules: &BTreeMap<String, String>) -> (RuntimeState, Option<String>) {
    if modules.is_empty() {
        return (
            RuntimeState::Degraded,
            Some("no_modules_installed".to_string()),
        );
    }

    let mut degraded_parts = Vec::new();
    let mut all_disabled = true;
    for (id, status) in modules {
        if status != "disabled" {
            all_disabled = false;
        }
        if status != "active" && status != "disabled" {
            degraded_parts.push(format!("{id}={status}"));
        }
    }

    if !degraded_parts.is_empty() {
        (RuntimeState::Degraded, Some(degraded_parts.join(", ")))
    } else if all_disabled {
        (RuntimeState::Disabled, None)
    } else {
        (RuntimeState::Active, None)
    }
}

pub fn write_status_snapshot(path: &Path, snapshot: &StatusSnapshot) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(snapshot)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    AtomicFileSink::new(path.to_path_buf()).write_bytes(&bytes)
}

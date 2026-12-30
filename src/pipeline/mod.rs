pub mod atomic_file;
pub mod transform;
pub mod worker;

use crate::diagnostics::StatusSnapshot;
use chrono::{DateTime, Local};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct RawTrainedChara {
    pub viewer_id: i64,
    pub trained_chara_id: i32,
    pub value: Value,
}

#[derive(Debug)]
pub enum CaptureEvent {
    TrainedCharaBatch {
        source: &'static str,
        entries: Vec<RawTrainedChara>,
        skipped: usize,
    },
    TeamTrials {
        captured_at: DateTime<Local>,
        payload: Value,
    },
    UpdateStatus(Box<StatusSnapshot>),
    Shutdown,
}

#[derive(Debug, Clone)]
pub struct PipelineConfig {
    pub output_dir: PathBuf,
    pub enrich_trained_chara: bool,
    pub status_path: Option<PathBuf>,
}

pub fn resolve_output_dir(configured: Option<&Path>, game_dir: &Path) -> PathBuf {
    if let Some(dir) = configured
        && dir.is_absolute()
    {
        return dir.to_path_buf();
    }

    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA")
        && !local_app_data.trim().is_empty()
    {
        return PathBuf::from(local_app_data)
            .join("UmaHowa")
            .join("captures");
    }

    if let Ok(user_profile) = std::env::var("USERPROFILE")
        && !user_profile.trim().is_empty()
    {
        return PathBuf::from(user_profile)
            .join("AppData")
            .join("Local")
            .join("UmaHowa")
            .join("captures");
    }

    game_dir.join("howa").join("captures")
}

use super::atomic_file::AtomicFileSink;
use super::transform::{
    attach_version_metadata, enrich_team_trials_json, normalize_trained_chara_value,
    redact_pii_fields,
};
use super::{CaptureEvent, PipelineConfig};
use crate::logging;
use crossbeam_channel::{Receiver, Sender, TrySendError};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::thread::JoinHandle;

const CHANNEL_CAPACITY: usize = 64;

pub struct CapturePipeline {
    tx: Sender<CaptureEvent>,
    handle: Option<JoinHandle<()>>,
}

impl CapturePipeline {
    pub fn spawn(config: PipelineConfig) -> Self {
        let (tx, rx) = crossbeam_channel::bounded(CHANNEL_CAPACITY);
        let handle = std::thread::Builder::new()
            .name("howa-capture-worker".to_string())
            .spawn(move || run_worker(rx, config))
            .ok();

        Self { tx, handle }
    }

    pub fn sender(&self) -> Sender<CaptureEvent> {
        self.tx.clone()
    }

    pub fn try_send(&self, event: CaptureEvent) {
        if let Err(TrySendError::Full(_)) = self.tx.try_send(event) {
            logging::warn("pipeline", "Capture channel full; dropping event");
        }
    }

    pub fn shutdown_and_join(&mut self) {
        let _ = self.tx.try_send(CaptureEvent::Shutdown);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    pub fn signal_shutdown_nonblocking(&self) {
        let _ = self.tx.try_send(CaptureEvent::Shutdown);
    }
}

fn run_worker(rx: Receiver<CaptureEvent>, config: PipelineConfig) {
    let mut trained_chara_cache: HashMap<(i64, i32), Value> = HashMap::new();

    while let Ok(event) = rx.recv() {
        match event {
            CaptureEvent::TrainedCharaBatch {
                source,
                entries,
                skipped,
            } => {
                let mut upserted = 0usize;
                for mut entry in entries {
                    normalize_trained_chara_value(&mut entry.value);
                    trained_chara_cache
                        .insert((entry.viewer_id, entry.trained_chara_id), entry.value);
                    upserted += 1;
                }
                logging::info(
                    "cache",
                    format!(
                        "Updated {upserted} trained chara entry(s) (skipped {skipped} unchanged) from {source}; cache size={}",
                        trained_chara_cache.len()
                    ),
                );
            }
            CaptureEvent::TeamTrials {
                captured_at,
                mut payload,
            } => {
                if config.enrich_trained_chara {
                    let (matched, candidates) =
                        enrich_team_trials_json(&mut payload, &trained_chara_cache);
                    logging::info(
                        "team_trials",
                        format!("Trained-character enrichment matched {matched}/{candidates} horse records"),
                    );
                }

                redact_pii_fields(&mut payload);
                attach_version_metadata(&mut payload);

                let bytes = match serde_json::to_vec_pretty(&payload) {
                    Ok(b) => b,
                    Err(e) => {
                        logging::error("team_trials", format!("Failed to serialize JSON: {e}"));
                        continue;
                    }
                };

                let filename = format!("TT-{}.json", captured_at.format("%Y%m%d_%H%M%S_%3f"));
                let target_path: PathBuf = config.output_dir.join("Team trials").join(&filename);
                let sink = AtomicFileSink::new(target_path.clone());

                match sink.write_bytes(&bytes) {
                    Ok(()) => {
                        logging::info(
                            "team_trials",
                            format!("Saved Team Trials result to {}", target_path.display()),
                        );
                    }
                    Err(e) => {
                        logging::error(
                            "team_trials",
                            format!("Failed to write {}: {e}", target_path.display()),
                        );
                    }
                }
            }
            CaptureEvent::Shutdown => {
                break;
            }
        }
    }
}

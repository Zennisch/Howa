use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SUPPORTED_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModulesConfig {
    #[serde(default = "default_true")]
    pub team_trials: bool,
    #[serde(default = "default_true")]
    pub enrich_trained_chara: bool,
    #[serde(default)]
    pub veterans: bool,
    #[serde(default)]
    pub champions_meeting: bool,
    #[serde(default)]
    pub room_match: bool,
    #[serde(default)]
    pub career: bool,
}

impl Default for ModulesConfig {
    fn default() -> Self {
        Self {
            team_trials: true,
            enrich_trained_chara: true,
            veterans: false,
            champions_meeting: false,
            room_match: false,
            career: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HowaConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub output_dir: Option<PathBuf>,
    #[serde(default)]
    pub modules: ModulesConfig,
    #[serde(default = "default_field_blacklist")]
    pub field_blacklist: Vec<String>,
    #[serde(default = "default_true")]
    pub diagnostics: bool,
}

impl Default for HowaConfig {
    fn default() -> Self {
        Self {
            schema_version: SUPPORTED_SCHEMA_VERSION,
            enabled: true,
            output_dir: None,
            modules: ModulesConfig::default(),
            field_blacklist: default_field_blacklist(),
            diagnostics: true,
        }
    }
}

fn default_schema_version() -> u32 {
    SUPPORTED_SCHEMA_VERSION
}

fn default_true() -> bool {
    true
}

pub fn default_field_blacklist() -> Vec<String> {
    vec![
        "_ownerViewerId".to_string(),
        "_viewerId".to_string(),
        "owner_viewer_id".to_string(),
        "viewer_id".to_string(),
        "<SimData>k__BackingField".to_string(),
        "<SimReader>k__BackingField".to_string(),
        "CreateTime".to_string(),
        "succession_history_array".to_string(),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigLoadStatus {
    Loaded,
    MissingUseDefault,
    InvalidFallback(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigLoadOutcome {
    pub config: HowaConfig,
    pub status: ConfigLoadStatus,
}

pub fn default_config_path(game_dir: &Path) -> PathBuf {
    game_dir.join("howa").join("config.json")
}

/// Loads and validates `howa/config.json`. Never modifies or deletes the source file on error.
pub fn load_from_path(path: &Path) -> ConfigLoadOutcome {
    let raw = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return ConfigLoadOutcome {
                config: HowaConfig::default(),
                status: ConfigLoadStatus::MissingUseDefault,
            };
        }
        Err(err) => {
            return ConfigLoadOutcome {
                config: HowaConfig::default(),
                status: ConfigLoadStatus::InvalidFallback(format!("failed to read config: {err}")),
            };
        }
    };

    parse_and_validate(&raw)
}

pub fn parse_and_validate(raw_json: &str) -> ConfigLoadOutcome {
    let trimmed = raw_json.trim_start_matches('\u{feff}');
    let parsed: HowaConfig = match serde_json::from_str(trimmed) {
        Ok(cfg) => cfg,
        Err(err) => {
            return ConfigLoadOutcome {
                config: HowaConfig::default(),
                status: ConfigLoadStatus::InvalidFallback(format!("invalid JSON: {err}")),
            };
        }
    };

    if parsed.schema_version != SUPPORTED_SCHEMA_VERSION {
        return ConfigLoadOutcome {
            config: HowaConfig::default(),
            status: ConfigLoadStatus::InvalidFallback(format!(
                "unsupported schema_version: {}",
                parsed.schema_version
            )),
        };
    }

    if let Some(ref dir) = parsed.output_dir {
        if dir.as_os_str().is_empty() || !dir.is_absolute() {
            return ConfigLoadOutcome {
                config: HowaConfig::default(),
                status: ConfigLoadStatus::InvalidFallback(
                    "output_dir must be null or an absolute path".to_string(),
                ),
            };
        }
    }

    ConfigLoadOutcome {
        config: parsed,
        status: ConfigLoadStatus::Loaded,
    }
}

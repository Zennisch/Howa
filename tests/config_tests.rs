use howa::config::{
    ConfigLoadStatus, HowaConfig, SUPPORTED_SCHEMA_VERSION, default_config_path, load_from_path,
    parse_and_validate,
};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("howa_test_{name}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn missing_config_uses_safe_defaults_without_creating_file() {
    let dir = temp_dir("missing_cfg");
    let path = default_config_path(&dir);
    let outcome = load_from_path(&path);

    assert_eq!(outcome.status, ConfigLoadStatus::MissingUseDefault);
    assert_eq!(outcome.config, HowaConfig::default());
    assert!(!path.exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn valid_config_parses_all_fields() {
    let raw = r#"{
        "schema_version": 1,
        "enabled": true,
        "output_dir": "D:\\UmaHowa\\captures",
        "modules": {
            "team_trials": true,
            "enrich_trained_chara": false
        },
        "diagnostics": false
    }"#;

    let outcome = parse_and_validate(raw);
    assert_eq!(outcome.status, ConfigLoadStatus::Loaded);
    assert_eq!(outcome.config.schema_version, SUPPORTED_SCHEMA_VERSION);
    assert_eq!(
        outcome.config.output_dir,
        Some(PathBuf::from(r"D:\UmaHowa\captures"))
    );
    assert!(outcome.config.modules.team_trials);
    assert!(!outcome.config.modules.enrich_trained_chara);
    assert!(!outcome.config.diagnostics);
}

#[test]
fn invalid_json_falls_back_without_modifying_original_file() {
    let dir = temp_dir("invalid_cfg");
    let path = default_config_path(&dir);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let bad_content = "{ not valid json";
    fs::write(&path, bad_content).unwrap();

    let outcome = load_from_path(&path);
    assert!(matches!(
        outcome.status,
        ConfigLoadStatus::InvalidFallback(_)
    ));
    assert_eq!(outcome.config, HowaConfig::default());
    assert_eq!(fs::read_to_string(&path).unwrap(), bad_content);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unsupported_schema_version_or_relative_output_dir_is_rejected() {
    let wrong_schema = r#"{"schema_version": 99}"#;
    assert!(matches!(
        parse_and_validate(wrong_schema).status,
        ConfigLoadStatus::InvalidFallback(_)
    ));

    let relative_dir = r#"{"schema_version": 1, "output_dir": "relative\\captures"}"#;
    assert!(matches!(
        parse_and_validate(relative_dir).status,
        ConfigLoadStatus::InvalidFallback(_)
    ));
}

use howa::pipeline::transform::{
    SeenTrainedCharaFilter, enrich_team_trials_json, normalize_trained_chara_value,
};
use serde_json::{Value, json};
use std::collections::HashMap;

#[test]
fn normalizes_trained_chara_keys_to_legacy_schema() {
    let mut value = json!({
        "trained_chara_id": 42,
        "skill_array": [{ "skill_id": 1001 }],
        "support_card_list": [{ "support_card_id": 2001, "limit_break_count": 4 }],
        "factor_info_array": [{ "factor_id": 3001 }],
        "succession_chara_array": [{
            "position_id": 1,
            "factor_info_array": [{ "factor_id": 4001 }]
        }],
        "wins": 10,
        "is_locked": 1
    });

    normalize_trained_chara_value(&mut value);

    assert_eq!(value["id"], 42);
    assert_eq!(value["acquiredSkillArray"][0]["skillId"], 1001);
    assert_eq!(value["supportCardArray"][0]["supportCardId"], 2001);
    assert_eq!(value["supportCardArray"][0]["limitBreakCount"], 4);
    assert_eq!(value["factorDataArray"][0]["factorId"], 3001);
    assert_eq!(value["successionCharaList"][0]["positionId"], 1);
    assert_eq!(
        value["successionCharaList"][0]["factorDataArray"][0]["factorId"],
        4001
    );
    assert_eq!(value["singleWinNum"], 10);
    assert_eq!(value["isLock"], 1);
}

#[test]
fn enriches_by_viewer_and_id_or_unique_fallback() {
    let mut cache: HashMap<(i64, i32), Value> = HashMap::new();
    cache.insert(
        (111, 10),
        json!({ "id": 10, "supportCardArray": [{ "supportCardId": 30001 }] }),
    );
    cache.insert(
        (222, 20),
        json!({ "id": 20, "supportCardArray": [{ "supportCardId": 30002 }] }),
    );
    // Ambiguous ID 30 across two viewers
    cache.insert((111, 30), json!({ "id": 30 }));
    cache.insert((222, 30), json!({ "id": 30 }));

    let mut tt_json = json!({
        "race_start_params_array": [{
            "round": 1,
            "race_horse_data_array": [
                { "viewer_id": 111, "trained_chara_id": 10, "card_id": 1001, "skill_array": [] },
                { "viewer_id": 0, "trained_chara_id": 20, "card_id": 1002, "skill_array": [] },
                { "viewer_id": 0, "trained_chara_id": 30, "card_id": 1003, "skill_array": [] }
            ]
        }]
    });

    let (matched, candidates) = enrich_team_trials_json(&mut tt_json, &cache);
    assert_eq!(candidates, 3);
    assert_eq!(matched, 2);

    let horses = tt_json["race_start_params_array"][0]["race_horse_data_array"]
        .as_array()
        .unwrap();
    assert_eq!(horses[0]["trained_chara_data"]["id"], 10);
    assert_eq!(horses[1]["trained_chara_data"]["id"], 20);
    assert!(horses[2].get("trained_chara_data").is_none());
}

#[test]
fn seen_filter_skips_only_previously_seen_positive_ids() {
    let mut filter = SeenTrainedCharaFilter::default();

    assert!(!filter.should_skip(111, 10));
    filter.mark_seen(111, 10);

    // Same viewer + positive ID is skipped on subsequent calls.
    assert!(filter.should_skip(111, 10));
    // New veteran ID or different viewer is not skipped.
    assert!(!filter.should_skip(111, 11));
    assert!(!filter.should_skip(222, 10));

    // Non-positive IDs are never marked or skipped.
    filter.mark_seen(111, 0);
    filter.mark_seen(111, -1);
    assert!(!filter.should_skip(111, 0));
    assert!(!filter.should_skip(111, -1));
    assert_eq!(filter.len(), 1);
}

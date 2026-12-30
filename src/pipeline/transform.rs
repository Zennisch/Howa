use serde_json::Value;
use std::collections::{HashMap, HashSet};

const PII_KEYS: &[&str] = &[
    "viewer_id",
    "viewerId",
    "_viewerId",
    "owner_viewer_id",
    "ownerViewerId",
    "_ownerViewerId",
];

#[derive(Debug, Default)]
pub struct SeenTrainedCharaFilter {
    seen: HashSet<(i64, i32)>,
}

impl SeenTrainedCharaFilter {
    pub fn should_skip(&self, viewer_id: i64, trained_chara_id: i32) -> bool {
        trained_chara_id > 0 && self.seen.contains(&(viewer_id, trained_chara_id))
    }

    pub fn mark_seen(&mut self, viewer_id: i64, trained_chara_id: i32) {
        if trained_chara_id > 0 {
            self.seen.insert((viewer_id, trained_chara_id));
        }
    }

    pub fn len(&self) -> usize {
        self.seen.len()
    }

    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}

pub fn normalize_trained_chara_value(value: &mut Value) {
    normalize_recursive(value, true);
}

fn normalize_recursive(value: &mut Value, is_root: bool) {
    match value {
        Value::Array(items) => {
            for item in items {
                normalize_recursive(item, false);
            }
        }
        Value::Object(map) => {
            let old = std::mem::take(map);
            for (key, mut child) in old {
                normalize_recursive(&mut child, false);
                map.insert(normalize_trained_chara_key(&key, is_root), child);
            }
        }
        _ => {}
    }
}

fn normalize_trained_chara_key(name: &str, is_root: bool) -> String {
    if is_root {
        let compat = match name {
            "trained_chara_id" => Some("id"),
            "skill_array" => Some("acquiredSkillArray"),
            "support_card_list" => Some("supportCardArray"),
            "race_result_list" => Some("singleModeRaceResultArray"),
            "succession_chara_array" => Some("successionCharaList"),
            "succession_num" => Some("successionCount"),
            "is_locked" => Some("isLock"),
            "wins" => Some("singleWinNum"),
            "nickname_id" => Some("nickNameId"),
            "nickname_id_array" => Some("nickNameIdArray"),
            _ => None,
        };
        if let Some(mapped) = compat {
            return mapped.to_string();
        }
    }

    if name == "factor_info_array" {
        return "factorDataArray".to_string();
    }

    let mut result = String::with_capacity(name.len());
    let mut uppercase_next = false;
    for ch in name.chars() {
        if ch == '_' {
            uppercase_next = true;
        } else if uppercase_next {
            result.extend(ch.to_uppercase());
            uppercase_next = false;
        } else {
            result.push(ch);
        }
    }
    result
}

fn lookup_cached_trained_chara(
    cache: &HashMap<(i64, i32), Value>,
    viewer_id: i64,
    trained_chara_id: i32,
) -> Option<&Value> {
    if viewer_id != 0 {
        return cache.get(&(viewer_id, trained_chara_id));
    }

    let mut matches = cache
        .iter()
        .filter(|((_, id), _)| *id == trained_chara_id)
        .map(|(_, val)| val);
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

/// Enriches horse objects inside a Team Trials `CommonResponse` JSON using cached `TrainedChara` data.
/// Returns `(matched, candidates)`.
pub fn enrich_team_trials_json(
    value: &mut Value,
    cache: &HashMap<(i64, i32), Value>,
) -> (usize, usize) {
    fn visit(
        value: &mut Value,
        cache: &HashMap<(i64, i32), Value>,
        matched: &mut usize,
        candidates: &mut usize,
    ) {
        match value {
            Value::Array(items) => {
                for item in items {
                    visit(item, cache, matched, candidates);
                }
            }
            Value::Object(map) => {
                for child in map.values_mut() {
                    visit(child, cache, matched, candidates);
                }

                let is_horse_data = map.contains_key("trained_chara_id")
                    && map.contains_key("card_id")
                    && map.contains_key("skill_array");
                let already_enriched = map.contains_key("trained_chara_data")
                    || map.contains_key("trainedCharaData")
                    || map.contains_key("<TrainedCharaData>k__BackingField");

                if is_horse_data && !already_enriched {
                    *candidates += 1;
                    let trained_chara_id = map
                        .get("trained_chara_id")
                        .and_then(Value::as_i64)
                        .and_then(|id| i32::try_from(id).ok());
                    let viewer_id = map.get("viewer_id").and_then(Value::as_i64).unwrap_or(0);

                    if let Some(id) = trained_chara_id
                        && let Some(trained) = lookup_cached_trained_chara(cache, viewer_id, id)
                    {
                        map.insert("trained_chara_data".to_string(), trained.clone());
                        *matched += 1;
                    }
                }
            }
            _ => {}
        }
    }

    let mut matched = 0;
    let mut candidates = 0;
    visit(value, cache, &mut matched, &mut candidates);
    (matched, candidates)
}

/// Recursively removes all account-identifying `viewer_id` fields before persistence.
pub fn redact_pii_fields(value: &mut Value) {
    match value {
        Value::Array(items) => {
            for item in items {
                redact_pii_fields(item);
            }
        }
        Value::Object(map) => {
            for &key in PII_KEYS {
                map.remove(key);
            }
            for child in map.values_mut() {
                redact_pii_fields(child);
            }
        }
        _ => {}
    }
}

pub fn attach_version_metadata(value: &mut Value) {
    if let Value::Object(map) = value {
        map.insert(
            "horseACT_version".to_string(),
            Value::String("1.1.7".to_string()),
        );
        map.insert(
            "howa_version".to_string(),
            Value::String(env!("CARGO_PKG_VERSION").to_string()),
        );
    }
}

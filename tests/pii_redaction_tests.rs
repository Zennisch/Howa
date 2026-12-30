use howa::pipeline::transform::redact_pii_fields;
use serde_json::json;

#[test]
fn redacts_all_viewer_id_variants_recursively() {
    let mut payload = json!({
        "viewer_id": 123456789,
        "_viewerId": 123456789,
        "race_start_params_array": [
            {
                "round": 1,
                "race_horse_data_array": [
                    {
                        "trained_chara_id": 42,
                        "viewer_id": 987654321,
                        "owner_viewer_id": 987654321,
                        "_ownerViewerId": 987654321,
                        "trained_chara_data": {
                            "id": 42,
                            "viewer_id": 987654321,
                            "viewerId": 987654321,
                            "ownerViewerId": 987654321,
                            "_viewerId": 987654321
                        }
                    }
                ]
            }
        ],
        "nested": {
            "owner_viewer_id": 555,
            "safe_field": "ok"
        }
    });

    redact_pii_fields(&mut payload);

    let serialized = serde_json::to_string(&payload).unwrap();
    assert!(!serialized.contains("viewer_id"));
    assert!(!serialized.contains("_viewerId"));
    assert!(!serialized.contains("owner_viewer_id"));
    assert!(!serialized.contains("_ownerViewerId"));
    assert!(!serialized.contains("123456789"));
    assert!(!serialized.contains("987654321"));
    assert_eq!(payload["nested"]["safe_field"], "ok");
    assert_eq!(
        payload["race_start_params_array"][0]["race_horse_data_array"][0]["trained_chara_data"]["id"],
        42
    );
}

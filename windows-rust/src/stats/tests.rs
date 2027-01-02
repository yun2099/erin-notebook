use super::*;
use crate::inventory;

fn database() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    inventory::initialize(&db).unwrap();
    initialize(&db).unwrap();
    db
}
fn capture(db: &mut Connection, who: &str, hour: u8, locations: Value) -> i64 {
    let payload = json!({
        "account":"가상 계정","server":"가상 서버","character":who,
        "captured_at":format!("2026-01-02T{hour:02}:30:00+09:00"),
        "locations":locations
    });
    inventory::sync(db, &payload).unwrap()["run_id"]
        .as_i64()
        .unwrap()
}
fn bag(n: i64) -> Value {
    json!({"bag":{"complete":true,"items":[{"name":"가상 원목","qty":n}]}})
}
fn seeded() -> Connection {
    let mut db = database();
    capture(&mut db, "한별", 1, bag(6));
    capture(&mut db, "한별", 2, bag(3));
    capture(&mut db, "두별", 3, bag(9));
    db
}
fn sample() -> Value {
    json!({"activity":"가상 채집","item":"가상 원목","character_id":1,
        "attempts":10,"quantity":12,"successes":5,"note":"연습용 기록"})
}
fn count(db: &Connection, table: &str) -> i64 {
    db.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}
fn approx(actual: &Value, expected: f64) {
    assert!(
        (actual.as_f64().unwrap() - expected).abs() < 1e-8,
        "{actual} != {expected}"
    );
}

#[test]
fn negative_zero_is_normalized_before_preview_and_storage() {
    let db = database();
    let input = json!({"activity":"가상 채집","item":"가상 원목","percent":-0.0});
    let parsed = Rate::parse(&input).unwrap();
    assert_eq!(parsed.percent.to_bits(), 0.0_f64.to_bits());
    let sheet = json!({
        "text":"활동,아이템,공식 확률(%)\n가상 채집,가상 원목,-0.0%",
        "apply":false
    });
    let preview = import(&db, &sheet).unwrap();
    let saved = rate(&db, &input).unwrap();
    for value in [&preview["rates"][0], &saved["summary"][0]] {
        assert_eq!(
            value["percent"].as_f64().unwrap().to_bits(),
            0.0_f64.to_bits()
        );
    }
}

#[test]
fn official_revisions_retain_sources_dates_and_distinguish_local_items() {
    let mut db = database();
    let items = json!({"bag":{"complete":true,"items":[
        {"name":"가상 원목","qty":1,"external_id":"가상 코드"},
        {"name":"가상 원목","qty":2,"variant":"대형"}
    ]}});
    capture(&mut db, "한별", 1, items);
    let mut t = json!({"activity":"  가상 채집 ","condition":" 예시 도구 ","item":"가상 원목",
        "percent":0,"source":"예제 1","effective_date":"2024-02-29"});
    rate(&db, &t).unwrap();
    t["percent"] = json!(100.0);
    t["source"] = json!("예제 2");
    t["effective_date"] = json!("2024-01-01");
    let state = rate(&db, &t).unwrap();
    assert_eq!(state["activities"], json!(["가상 채집"]));
    let summary = &state["summary"][0];
    assert_eq!(summary["sample_count"], 0);
    assert_eq!(summary["quantity"], 0);
    assert_eq!(summary["attempts"], 0);
    assert!(summary["yield_per_attempt"].is_null() && summary["success_percent"].is_null());
    assert_eq!(summary["condition"], "예시 도구");
    assert_eq!(summary["source"], "예제 2");
    approx(&summary["percent"], 100.0);
    let history = rate_history(&db, &t).unwrap();
    let history = history["history"].as_array().unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0]["source"], "예제 2");
    assert_eq!(history[1]["effective_date"], "2024-02-29");
    approx(&history[1]["percent"], 0.0);
    assert_eq!(count(&db, "items"), 3);
    let local: i64 = db
        .query_row(
            "SELECT count(*) FROM items i JOIN official_rates r ON r.item_id=i.id
        WHERE external_key IS NULL AND variant=''",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(local, 2);
    initialize(&db).unwrap();
    assert_eq!(state, read(&db, &json!({"character_id":1})).unwrap());
}

#[test]
fn invalid_rate_fields_leave_no_activities_items_or_revisions() {
    let db = database();
    for (k, v) in [
        ("item", json!(" ")),
        ("activity", json!("항".repeat(161))),
        ("condition", json!("조".repeat(201))),
        ("source", json!("출".repeat(1001))),
        ("percent", json!(100.01)),
        ("percent", json!(-1)),
        ("percent", json!("NaN")),
        ("effective_date", json!("2023-02-29")),
        ("effective_date", json!("2024-1-02")),
        ("effective_date", json!("2024- 1-02")),
        ("effective_date", json!("0000-10-03")),
    ] {
        let mut entry = json!({"item":"가상 원목","activity":"가상 채집","percent":20.5});
        entry[k] = v;
        assert!(rate(&db, &entry).is_err(), "{entry}");
    }
    for name in ["items", "activities", "official_rates"] {
        assert_eq!(count(&db, name), 0)
    }
}

#[test]
fn upgrade_preserves_existing_v040_data_and_reuses_local_items() {
    use crate::{cli::market, master, merchant, recipes};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v040.sqlite");
    // Open the same subsystems as the v0.4.0 server before adding stats.
    let open = || {
        let db = Connection::open(&path).unwrap();
        inventory::initialize(&db).unwrap();
        recipes::initialize(&db).unwrap();
        merchant::initialize(&db).unwrap();
        market::initialize(&db).unwrap();
        db
    };
    let mut db = open();
    let stock = json!({"account":"가상 계정","server":"가상 서버","character":"한별",
                       "locations":bag(15)});
    inventory::sync_with_gold(&mut db, &stock, Some(1234)).unwrap();
    let master = json!({"items":[{"DisplayName":"가상 판자","Alterable":true,
                                 "ProducedPerWork":2,"MissingIngredients":[]}]});
    master::save(&mut db, None, Some(master)).unwrap();
    let mut edit = recipes::read(&db).unwrap()["recipes"][0].clone();
    edit["seconds"] = json!(30);
    edit["inputs"] = json!([{"name":"가상 원목","qty":3}]);
    recipes::save(&mut db, &edit).unwrap();
    for offer in [
        json!({"kind":"trade","name":"가상 판자","qty":1,"npc":"가상 상인",
               "period":"unlimited","inputs":[{"name":"가상 원목","qty":4}]}),
        json!({"kind":"shop","name":"가상 원목","qty":1,"npc":"가상 상인",
               "period":"unlimited","price":100}),
    ] {
        merchant::save(&db, &json!({"character_id":1,"offer":offer})).unwrap();
    }
    merchant::record(&db, &json!({"character_id":1,"id":1,"count":1})).unwrap();
    market::save(
        &db,
        &json!({"entries":[{"name":"가상 원목","checked_at":"2026-01-02T12:00:00Z",
                     "rows":[{"in_stock":true,"min_unit_price":3}]}]}),
    )
    .unwrap();
    let existing = |db: &Connection| {
        [
            inventory::inventory(db, 1, None).unwrap(),
            master::read(db).unwrap(),
            recipes::read(db).unwrap(),
            merchant::read(db, &json!({"character_id":1})).unwrap(),
            market::read(db).unwrap(),
        ]
    };
    let expected = existing(&db);
    assert_eq!(expected[0]["gold"], 1234);
    assert_eq!(expected[2]["recipes"][0]["seconds"], 30);
    assert_eq!(expected[3]["offers"].as_array().unwrap().len(), 2);
    assert!(!db.table_exists(None, "activities").unwrap());
    drop(db);

    let db = open();
    initialize(&db).unwrap();
    assert_eq!(read(&db, &sample()).unwrap()["summary"], json!([]));
    assert_eq!(existing(&db), expected);
    observe(&db, &sample()).unwrap();
    drop(db);
    let db = open();
    initialize(&db).unwrap();
    assert_eq!(read(&db, &sample()).unwrap()["summary"][0]["quantity"], 12);
    assert_eq!(existing(&db), expected);
    assert_eq!(count(&db, "items"), 1);
    assert_eq!(count(&db, "merchant_usage"), 1);
    assert!(!db
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .exists([])
        .unwrap());
}

#[test]
fn import_bom_csv_tsv_preview_only_changes_and_commit_rechecks() {
    let db = database();
    let csv="\u{feff}활동,조건,아이템,공식 확률(%),출처,적용일\r\n가상 채집,예시 도구,가상 원목,15.25%,\"가상 표, 1\",2024-01-01\r\n";
    let mut data = json!({"text":csv,"apply":false});
    let draft = import(&db, &data).unwrap();
    assert_eq!(draft["rates"][0]["change"], "add");
    assert_eq!(draft["rates"][0]["source"], "가상 표, 1");
    approx(&draft["rates"][0]["percent"], 15.25);
    for name in ["items", "activities", "official_rates"] {
        assert_eq!(count(&db, name), 0)
    }
    data["apply"] = json!(true);
    import(&db, &data).unwrap();
    import(&db, &data).unwrap();
    assert_eq!(count(&db, "official_rates"), 1);
    data["apply"] = json!(false);
    assert_eq!(import(&db, &data).unwrap()["rates"], json!([]));
    let tsv="활동\t조건\t아이템\t공식 확률(%)\t출처\t적용일\n가상 채집\t예시 도구\t가상 원목\t12.75\t예시 수정\t\n가상 채집\t\t가상 밀\t0\t\t";
    data["text"] = json!(tsv);
    let draft = import(&db, &data).unwrap();
    assert_eq!(draft["rates"][0]["change"], "update");
    assert_eq!(draft["rates"][1]["change"], "add");
    assert_eq!(count(&db, "official_rates"), 1);
    data["apply"] = json!(true);
    let state = import(&db, &data).unwrap();
    assert_eq!(state["summary"].as_array().unwrap().len(), 2);
    assert_eq!(count(&db, "official_rates"), 3);
}

#[test]
fn invalid_table_or_failed_insert_rolls_back_entire_import() {
    let db = database();
    let head = "활동,아이템,공식 확률(%)\n가상 채집,가상 원목,2.5%\n";
    for line in [
        "가상 채집,예제,NaN",
        "가상 채집,예제,inf",
        "가상 채집,예제,-2",
        "가상 채집,예제,150",
        "가상 채집,가상 원목,10",
        "가상 채집,\"미완성,10",
        "가상 채집,예제",
    ] {
        let data = json!({"text":format!("{head}{line}"),"apply":true});
        assert!(import(&db, &data).is_err(), "{line}");
    }
    db.execute_batch(
        "CREATE TRIGGER fail_second BEFORE INSERT ON official_rates WHEN NEW.percent=90
                    BEGIN SELECT RAISE(ABORT,'fixture'); END;",
    )
    .unwrap();
    let data = json!({"text":format!("{head}가상 채집,가상 밀,90"),"apply":true});
    assert!(import(&db, &data).is_err());
    for name in ["activities", "items", "official_rates"] {
        assert_eq!(count(&db, name), 0)
    }
}

#[test]
fn delta_requires_good_captures_for_the_same_locations_and_character() {
    let mut db = seeded();
    let other = capture(
        &mut db,
        "한별",
        5,
        json!({"personal":{"complete":true,"items":[]}}),
    );
    let partial = capture(
        &mut db,
        "한별",
        6,
        json!({"bag":{"complete":true,"items":[]},
        "personal":{"complete":false,"error":"예시 실패"}}),
    );
    let same_time = capture(&mut db, "한별", 1, bag(99));
    for (a, b) in [
        (1, 1),
        (2, 1),
        (1, 3),
        (1, other),
        (1, partial),
        (1, same_time),
        (1, 99),
    ] {
        assert!(delta(&db, &json!({"character_id":1,"before_run":a,"after_run":b})).is_err());
    }
    let mut request = json!({"character_id":1,"before_run":1,"after_run":2,"item":"가상 원목"});
    let result = delta(&db, &request).unwrap();
    assert_eq!(result["before"], 6);
    assert_eq!(result["after"], 3);
    assert_eq!(result["change"], -3);
    request["item"] = json!("가상 밀");
    assert_eq!(delta(&db, &request).unwrap()["change"], 0);
}

#[test]
fn delta_merges_a_move_but_keeps_ambiguous_item_ids_out_of_changes() {
    let mut db = database();
    let items = |bag: i64, shared: i64, variant: &str, more: &str| {
        json!({
            "bag":{"complete":true,"items":[{"name":"가상 원목","qty":bag},
                {"name":"가상 과일","qty":1,"variant":variant},{"name":more,"qty":5}]},
            "shared":{"complete":true,"items":[{"name":"가상 원목","qty":shared}]}
        })
    };
    capture(&mut db, "한별", 1, items(1, 4, "소형", "가상 밀"));
    capture(&mut db, "한별", 3, items(4, 1, "대형", "가상 모래"));
    let mut input = json!({"character_id":1,"before_run":1,"after_run":2});
    let result = delta(&db, &input).unwrap();
    assert_eq!(result["ambiguous"], json!(["가상 과일"]));
    let rows = result["changed"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows
        .iter()
        .any(|v| v["item"] == "가상 모래" && v["change"] == 5));
    assert!(rows
        .iter()
        .any(|v| v["item"] == "가상 밀" && v["change"] == -5));
    input["item"] = json!("가상 과일");
    assert!(delta(&db, &input).is_err());
}

#[test]
fn confirmed_intervals_have_shared_attempts_and_independent_cancellations() {
    let db = seeded();
    let mut t = sample();
    t["before_run"] = json!(1);
    t["confirmed"] = json!(true);
    assert!(observe(&db, &t).is_err());
    t["after_run"] = json!(2);
    t["confirmed"] = json!(false);
    assert!(observe(&db, &t).is_err());
    t["confirmed"] = json!(true);
    let a = observe(&db, &t).unwrap();
    assert_eq!(a["observations"][0]["raw_change"], -3);
    assert_eq!(a["observations"][0]["quantity"], 12);
    assert!(observe(&db, &t).is_err());
    let mut other = t.clone();
    other["item"] = json!("가상 밀");
    other["attempts"] = json!(11);
    assert!(observe(&db, &other).is_err());
    other["attempts"] = json!(10);
    observe(&db, &other).unwrap();
    let mut undo = json!({"character_id":2,"observation_id":1});
    assert!(cancel(&db, &undo).is_err());
    undo["character_id"] = json!(1);
    let state = cancel(&db, &undo).unwrap();
    assert_eq!(state["observations"].as_array().unwrap().len(), 1);
    assert_eq!(state["observations"][0]["item"], "가상 밀");
    assert!(cancel(&db, &undo).is_err());
    t["attempts"] = json!(14);
    assert!(observe(&db, &t).is_err());
    let state = cancel(&db, &json!({"scope":"all","observation_id":2})).unwrap();
    assert_eq!(state["summary"], json!([]));
    let state = observe(&db, &t).unwrap();
    assert_eq!(state["summary"][0]["attempts"], 14);
    assert_eq!(count(&db, "observations"), 3);
    assert_eq!(count(&db, "observation_cancellations"), 2);
}

#[test]
fn observations_validate_counts_and_bounds() {
    let db = seeded();
    for (k, v) in [
        ("character_id", json!(99)),
        ("attempts", json!(0)),
        ("attempts", json!(1_000_000_001)),
        ("quantity", json!(-1)),
        ("quantity", json!(1_000_000_000_001_i64)),
        ("quantity", json!(1.5)),
        ("quantity", json!(4)),
        ("successes", json!(0)),
        ("successes", json!(-1)),
        ("successes", json!(11)),
        ("successes", json!("4")),
        ("note", json!("글".repeat(301))),
    ] {
        let mut entry = sample();
        entry[k] = v;
        assert!(observe(&db, &entry).is_err(), "{entry}");
    }
    assert_eq!(count(&db, "observations"), 0);
    assert_eq!(count(&db, "activities"), 0);
    assert!(read(&db, &json!({"scope":"group"})).is_err());
}

#[test]
fn wilson_intervals_cover_zero_all_and_partial_success() {
    let db = seeded();
    for (i, (success, low, high, within)) in [
        (0, 0., 27.7532799863, false),
        (5, 23.6593090513, 76.3406909487, true),
        (10, 72.2467200137, 100., false),
    ]
    .into_iter()
    .enumerate()
    {
        let target = format!("가상 품목 {i}");
        let mut entry = sample();
        entry["item"] = json!(target);
        entry["successes"] = json!(success);
        entry["quantity"] = json!(success);
        let initial = observe(&db, &entry).unwrap();
        assert!(initial["summary"][i]["within_ci"].is_null());
        let s = rate(
            &db,
            &json!({"character_id":1,"activity":"가상 채집","item":target,"percent":50}),
        )
        .unwrap();
        let row = &s["summary"][i];
        approx(&row["success_percent"], success as f64 * 10.);
        approx(&row["ci_low_percent"], low);
        approx(&row["ci_high_percent"], high);
        assert_eq!(row["within_ci"], within);
    }
}

#[test]
fn global_rollup_weights_attempts_and_never_infers_missing_successes() {
    let db = seeded();
    let mut t = sample();
    let a = observe(&db, &t).unwrap();
    approx(&a["summary"][0]["yield_per_attempt"], 1.2);
    t["character_id"] = json!(2);
    t["attempts"] = json!(1);
    t["quantity"] = json!(4);
    t["successes"] = json!(1);
    let b = observe(&db, &t).unwrap();
    approx(&b["summary"][0]["yield_per_attempt"], 4.);
    let all = read(&db, &json!({"scope":"all","character_id":1})).unwrap();
    let summary = &all["summary"][0];
    assert_eq!(summary["attempts"], 11);
    assert_eq!(summary["sample_count"], 2);
    assert_eq!(summary["quantity"], 16);
    approx(&summary["yield_per_attempt"], 16. / 11.);
    approx(&summary["success_percent"], 600. / 11.);
    assert_eq!(all["observations"][0]["character"], "두별");
    assert_eq!(all["observations"][0]["server"], "가상 서버");
    assert_eq!(all["observations"][0]["account"], "가상 계정");
    t["successes"] = Value::Null;
    t["scope"] = json!("all");
    let state = observe(&db, &t).unwrap();
    let row = &state["summary"][0];
    for key in [
        "successes",
        "success_percent",
        "ci_low_percent",
        "ci_high_percent",
        "within_ci",
    ] {
        assert!(row[key].is_null(), "{key}")
    }
    assert_eq!(row["attempts"], 12);
    let selected = read(&db, &json!({"character_id":1})).unwrap();
    approx(&selected["summary"][0]["success_percent"], 50.);
    let state = cancel(&db, &json!({"scope":"all","observation_id":3})).unwrap();
    approx(&state["summary"][0]["success_percent"], 600. / 11.);
}

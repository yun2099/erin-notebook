use super::*;

fn recipe(name: &str, n: Count, seconds: Count, facility: &str, from: &[(&str, Count)]) -> Recipe {
    Recipe {
        id: name.into(),
        name: name.into(),
        kind: "alter".into(),
        variant: String::new(),
        yield_qty: n,
        seconds: Some(seconds),
        facility: facility.into(),
        levels: vec![],
        inputs: from
            .iter()
            .map(|(part, qty)| Part {
                name: (*part).into(),
                qty: *qty,
            })
            .collect(),
    }
}
fn req(name: &str, qty: Count) -> Request {
    serde_json::from_value(json!({"recipe_id":name,"qty":qty})).unwrap()
}
fn inventory(rows: &[(&str, Count)]) -> Value {
    json!({"rows":rows.iter().map(|(name,qty)|json!({"name":name,"subtotal":qty})).collect::<Vec<_>>(),
        "locations":{"bag":{"status":"ok"},"personal":{"status":"ok"},"shared":{"status":"ok"}}})
}

#[test]
fn joint_demand_rounds_once_reuses_surplus_and_charges_existing_stock_once() {
    let recipes = vec![
        recipe(
            "상자",
            1,
            10,
            "조립",
            &[("판재", 2), ("못", 1), ("주괴", 1)],
        ),
        recipe("판재", 1, 20, "절단", &[("주괴", 2), ("원목", 3)]),
        recipe("못", 2, 30, "단조", &[("주괴", 3)]),
        recipe("주괴", 4, 60, "용광로", &[("광석", 5)]),
    ];
    let stock = inventory(&[
        ("상자", 1),
        ("판재", 1),
        ("주괴", 1),
        ("광석", 2),
        ("원목", 3),
    ]);
    let result = solve(&req("상자", 2), &recipes, &stock).unwrap();
    // Only one box, one plank, one batch of nails, two batches of ingots.
    let steps = result["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 4);
    assert_eq!(steps[0]["needed"], 6);
    assert_eq!(steps[0]["batches"], 2);
    assert_eq!(steps[0]["extra"], 3);
    assert_eq!(
        result["raw"],
        json!([{"name":"광석","needed":10,"used":2,"missing":8}])
    );
    assert_eq!(
        result["times"],
        json!({"serial":180,"facility":160,"slots":100})
    );
    assert_eq!(result["elapsed_sec"], 180);
    assert_eq!(result["steps"][3]["stage"], 3);
    assert!(solve(&req("상자", 1), &recipes, &stock).unwrap()["steps"]
        .as_array()
        .unwrap()
        .is_empty());
}
#[test]
fn slots_respect_dependencies_tiers_and_facility_sharing() {
    let mut book = vec![
        recipe("결과", 1, 20, "조립", &[("중간1", 1), ("중간2", 1)]),
        recipe("중간1", 1, 10, "통합", &[("갑", 1)]),
        recipe("중간2", 1, 15, "통합", &[("을", 1)]),
    ];
    book[0].levels = vec![
        Reduction {
            level: 2,
            reduction_sec: 5,
        },
        Reduction {
            level: 4,
            reduction_sec: 10,
        },
    ];
    let mut q = req("결과", 3);
    q.levels.insert("조립".into(), 3);
    q.mode = Mode::Slots;
    q.facility_slots.insert("통합".into(), 3);
    let plan = solve(&q, &book, &Value::Null).unwrap();
    assert_eq!(plan["work_sec"], 120);
    assert_eq!(
        plan["times"],
        json!({"serial":120,"facility":120,"slots":55})
    );
    assert_eq!(plan["steps"][2]["start_sec"], 25);
    assert_eq!(plan["steps"][2]["unit_sec"], 15);
    q.shared_slots = true;
    q.slots = Some(1);
    assert_eq!(solve(&q, &book, &Value::Null).unwrap()["elapsed_sec"], 120);
    q.slots = Some(0);
    assert!(solve(&q, &book, &Value::Null).is_err());
}
#[test]
fn incomplete_ingredients_and_missing_time_are_not_raw_materials_or_zero_time() {
    let mut book = vec![
        recipe("결과", 1, 10, "A", &[("미완성", 1)]),
        recipe("미완성", 2, 0, "B", &[]),
    ];
    let mut result = solve(&req("결과", 1), &book, &Value::Null).unwrap();
    assert!(result["elapsed_sec"].is_null());
    assert_eq!(result["raw"], json!([]));
    assert_eq!(result["blocked"][0]["name"], "미완성");
    book[1].inputs.push(Part {
        name: "가루".into(),
        qty: 2,
    });
    book[1].seconds = None;
    result = solve(&req("결과", 1), &book, &Value::Null).unwrap();
    assert_eq!(result["known_work_sec"], 10);
    assert_eq!(result["raw"][0]["missing"], 2);
    assert!(result["elapsed_sec"].is_null());
    let covered = solve(&req("결과", 1), &book, &inventory(&[("미완성", 1)])).unwrap();
    assert_eq!(covered["elapsed_sec"], 10);
}
#[test]
fn selected_variant_controls_cycle_and_oversized_plans_are_rejected() {
    let mut alt = recipe("나", 1, 0, "B", &[("원료", 2)]);
    alt.id = "다른 방법".into();
    let book = vec![
        recipe("가", 1, 30, "A", &[("나", 1)]),
        recipe("나", 1, 5, "B", &[("가", 1)]),
        alt,
    ];
    let mut q = req("가", 1);
    assert!(solve(&q, &book, &Value::Null)
        .unwrap_err()
        .contains("가 → 나 → 가"));
    q.choices.insert("나".into(), "다른 방법".into());
    assert_eq!(
        solve(&q, &book, &Value::Null).unwrap()["raw"][0]["missing"],
        2
    );
    let big = vec![recipe("가", 1, 1000, "A", &[("나", 1_000_000_000)])];
    assert!(solve(&req("가", 1_000_000_000), &big, &Value::Null).is_err());
}
#[test]
fn compressed_slot_assignment_matches_individual_scheduling_including_ties() {
    for initial in [vec![0], vec![1, 7, 10], vec![6, 0, 0, 2]] {
        for at in [0, 4, 8] {
            for seconds in [1, 3, 6] {
                for n in 1..40 {
                    let mut free = initial.clone();
                    let mut expected = initial.clone();
                    let mut end = 0;
                    for _ in 0..n {
                        let slot = expected.iter_mut().min_by_key(|s| (**s).max(at)).unwrap();
                        *slot = (*slot).max(at) + seconds;
                        end = end.max(*slot);
                    }
                    assert_eq!(place(&mut free, at, seconds, n).unwrap().1, end);
                    assert_eq!(free, expected);
                }
            }
        }
    }
    let mut free = vec![0; 64];
    assert_eq!(
        place(&mut free, 0, 5, 1_000_000_000_000).unwrap().1,
        78_125_000_000
    );
}

#[test]
fn actual_db_uses_latest_character_and_shared_stock_without_reserving_anything() {
    let mut db = Connection::open_in_memory().unwrap();
    inventory::initialize(&db).unwrap();
    recipes::initialize(&db).unwrap();
    let saved = recipes::save(
        &mut db,
        &json!({"name":"실","kind":"alter","yield_qty":2,
        "inputs":[{"name":"양털","qty":5}],"seconds":10,"facility":"물레","levels":[]}),
    )
    .unwrap();
    let mut q = req(saved["recipes"][0]["id"].as_str().unwrap(), 6);
    for (name, bag, shared) in [("A", 1, 1), ("B", 30, 4)] {
        let payload = json!({"account":"계정","server":"테스트","character":name,"locations":{
            "bag":{"complete":true,"items":[{"name":"양털","qty":bag}]},
            "personal":{"complete":true,"items":[{"name":"양털","qty":2}]},
            "shared":{"complete":true,"items":[{"name":"양털","qty":shared}]}
        }});
        inventory::sync(&mut db, &payload).unwrap();
    }
    q.character_id = Some(1);
    let plan = calculate(&db, &q).unwrap();
    assert_eq!(plan["raw"][0]["missing"], 8);
    assert_eq!(calculate(&db, &q).unwrap(), plan);
    q.character_id = Some(2);
    assert_eq!(calculate(&db, &q).unwrap()["raw"], json!([]));
}

#[test]
fn comparison_uses_shortage_as_is_and_deducts_only_components() {
    let recipes = [recipe("판재", 2, 30, "목공대", &[("원목", 3)])];
    let stock = inventory(&[("판재", 7), ("원목", 2)]);
    let mut request: Request = serde_json::from_value(json!({"name":"판재","qty":3})).unwrap();
    let result = solve(&request, &recipes, &stock).unwrap();
    assert_eq!(result["elapsed_sec"], 60);
    assert_eq!(result["raw"][0]["missing"], 4);
    request.name = Some("원목".into());
    assert!(solve(&request, &recipes, &stock).is_err());
}

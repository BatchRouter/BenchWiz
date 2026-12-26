use super::*;
use tempfile::tempdir;

fn reference() -> Run {
    Run::new(
        " Lin ".into(),
        "CPU".into(),
        "GPU".into(),
        16,
        BASE.map(Some),
    )
}

#[test]
fn categories_have_equal_weight_before_rounding() {
    let mut run = reference();
    assert_eq!(run.score(), Some(1000));
    for (index, jobs) in GROUPS.iter().enumerate() {
        run.values = BASE.map(Some);
        for job in jobs.clone() {
            run.values[job] = Some(BASE[job] * 2.);
        }
        assert_eq!(run.group(index), Some(2000));
        assert_eq!(run.score(), Some(1189));
    }
    run.values = BASE.map(Some);
    run.values[0] = Some(8. * BASE[0]);
    assert_eq!(run.group(0), Some(2000));
    assert_eq!(run.score(), Some(1189));
    assert_eq!(run.group(4), None);
}

#[test]
fn ranking_uses_only_complete_runs_and_preserves_indices() {
    let mut partial = reference();
    partial.values[7] = None;
    assert_eq!(partial.group(2), Some(1000));
    assert_eq!(partial.group(3), None);
    assert_eq!(partial.score(), None);
    let mut fast = reference();
    fast.values = BASE.map(|value| Some(1.5 * value));
    fast.imported = true;
    let board = Board {
        runs: vec![partial, reference(), fast, reference()],
        ..Board::default()
    };
    assert_eq!(board.ranking(), [2, 1, 3]);
}

#[test]
fn exports_round_trip_and_imports_cannot_claim_local_origin() {
    let dir = tempdir().unwrap();
    let local = dir.path().join(HISTORY);
    let share = dir.path().join("friend.json");
    let mut run = reference();
    run.values[0] = Some(3898.0547238551893);
    run.export(&share).unwrap();
    assert!(run.export(&local).is_err());
    let mut board = Board::load_from(&local).unwrap();
    board.import(&share).unwrap();
    let mut loaded = Board::load_from(&local).unwrap();
    assert_eq!(loaded.runs[0].name, "Lin");
    assert!(loaded.runs[0].imported);
    assert_eq!(loaded.runs[0].values, run.values);
    assert_eq!(loaded.runs[0].score(), run.score());
    assert!(loaded.import(&share).is_err());
    assert!(loaded.add(run.clone()).is_err());
    run.at -= 1;
    loaded.add(run.clone()).unwrap();
    assert_eq!(loaded.runs[1], run);
    loaded.remove(0).unwrap();
    assert_eq!(Board::load_from(&local).unwrap().runs, [run]);
    assert!(loaded.remove(1).is_err());
}

#[test]
fn bad_shares_do_not_change_history() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(HISTORY);
    let share = dir.path().join("share.json");
    let mut board = Board::load_from(&path).unwrap();
    board.add(reference()).unwrap();
    let original = fs::read(&path).unwrap();
    let mut run = reference();
    run.name = "Other".into();
    let valid = serde_json::json!({"suite": Suite::V1, "run": run});
    for (field, invalid) in [
        ("name", serde_json::json!("Alice\nBob")),
        ("cpu", serde_json::json!("x".repeat(161))),
        ("at", serde_json::json!(0)),
        ("ram_gib", serde_json::json!(u32::MAX)),
        ("score", serde_json::json!(999999)),
        ("values", serde_json::json!(vec![None::<f64>; 10])),
    ] {
        let mut data = valid.clone();
        data["run"][field] = invalid;
        fs::write(&share, data.to_string()).unwrap();
        assert!(board.import(&share).is_err(), "{field}");
    }
    for data in [
        valid
            .to_string()
            .replace("benchwiz-hardware-v1", "benchwiz-hardware-v2"),
        valid.to_string().replace("4000.0", "1e300"),
        valid.to_string().replace("4000.0", "-1"),
        valid.to_string().replace("4000.0", "0"),
        format!("{}{valid}", " ".repeat(16384)),
        "{".into(),
    ] {
        fs::write(&share, data).unwrap();
        assert!(board.import(&share).is_err());
    }
    assert_eq!(board.runs.len(), 1);
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn stale_writers_lock_contention_and_corruption_preserve_saved_data() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(HISTORY);
    let mut board = Board::load_from(&path).unwrap();
    board.add(reference()).unwrap();
    let mut stale = Board::load_from(&path).unwrap();
    let lock = File::create(dir.path().join(LOCK)).unwrap();
    lock.try_lock().unwrap();
    assert!(board.remove(0).is_err());
    drop(lock);
    let mut added = reference();
    added.at += 1;
    board.add(added).unwrap();
    assert!(stale.remove(0).is_err());
    assert_eq!(stale.runs.len(), 1);
    assert_eq!(Board::load_from(&path).unwrap().runs, board.runs);
    fs::write(&path, "broken").unwrap();
    assert!(board.remove(1).is_err());
    assert_eq!(board.runs.len(), 2);
    assert_eq!(fs::read(&path).unwrap(), b"broken");
}

#[test]
fn hardware_lock_is_independent_of_history_and_released_after_a_run() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(HISTORY);
    let mut first = Board::load_from(&path).unwrap();
    let second = Board::load_from(&path).unwrap();
    let reservation = first.reserve_hardware().unwrap();
    assert!(second.reserve_hardware().is_err());
    first.add(reference()).unwrap();
    drop(reservation);
    assert!(second.reserve_hardware().is_ok());
}

use super::*;
use tempfile::tempdir;

fn reference() -> Run {
    Run::new(
        " Lin ".into(),
        "CPU".into(),
        "GPU".into(),
        16,
        Preset::Qhd,
        [true; 10],
        vec![BASE.map(Some)],
    )
}

#[test]
fn categories_have_equal_weight_before_rounding() {
    let mut run = reference();
    assert_eq!(run.score(), Some(1000));
    for (index, jobs) in GROUPS.iter().enumerate() {
        run.passes[0] = BASE.map(Some);
        for job in jobs.clone() {
            run.passes[0][job] = Some(BASE[job] * 2.);
        }
        run.summarize();
        assert_eq!(run.group(index), Some(2000));
        assert_eq!(run.score(), Some(1189));
    }
    run.passes[0] = BASE.map(Some);
    run.passes[0][0] = Some(8. * BASE[0]);
    run.summarize();
    assert_eq!(run.group(0), Some(2000));
    assert_eq!(run.score(), Some(1189));
    assert_eq!(run.group(4), None);
}

#[test]
fn ranking_uses_only_complete_runs_and_preserves_indices() {
    let mut partial = reference();
    partial.passes[0][7] = None;
    partial.summarize();
    assert_eq!(partial.group(2), Some(1000));
    assert_eq!(partial.group(3), None);
    assert_eq!(partial.score(), None);
    let mut fast = reference();
    fast.passes[0] = BASE.map(|value| Some(1.5 * value));
    fast.summarize();
    fast.imported = true;
    let mut hd = reference();
    hd.preset = Preset::Hd;
    let mut repeated = reference();
    repeated.passes = vec![BASE.map(Some); 3];
    let mut failed = repeated.clone();
    failed.passes[1][7] = None;
    failed.summarize();
    let board = Board {
        runs: vec![
            partial,
            reference(),
            fast,
            reference(),
            hd,
            repeated,
            failed,
        ],
        ..Board::default()
    };
    assert_eq!(board.ranking(Preset::Qhd, 1), [2, 1, 3]);
    assert_eq!(board.ranking(Preset::Hd, 1), [4]);
    assert_eq!(board.ranking(Preset::Qhd, 3), [5]);
    assert!(board.ranking(Preset::Ultra, 1).is_empty());
}

#[test]
fn extreme_and_standard_4k_keep_separate_rankings_after_upgrade() {
    let dir = tempdir().unwrap();
    let old = dir.path().join(LEGACY_HISTORY);
    let path = dir.path().join(HISTORY);
    let mut standard = reference();
    standard.preset = Preset::Ultra;
    let mut extreme = standard.clone();
    extreme.preset = Preset::Extreme;
    assert_eq!(standard.preset.resolution(), extreme.preset.resolution());
    assert_eq!(standard.preset.seconds(), 8);
    assert_eq!(extreme.preset.seconds(), 20);
    let legacy = serde_json::json!({"suite": Suite::V2, "runs": [standard]}).to_string();
    fs::write(&old, &legacy).unwrap();
    let mut board = Board::load_from(&path).unwrap();
    assert_eq!(board.runs, [standard.clone()]);
    assert!(!path.exists());
    assert!(board.add(standard.clone()).is_err());
    assert!(!path.exists());
    board.add(extreme.clone()).unwrap();
    let mut loaded = Board::load_from(&path).unwrap();
    assert_eq!(loaded.runs, [extreme, standard.clone()]);
    assert_eq!(loaded.ranking(Preset::Extreme, 1), [0]);
    assert_eq!(loaded.ranking(Preset::Ultra, 1), [1]);
    assert_eq!(loaded.runs[1].score(), Some(1000));
    loaded.remove(1).unwrap();
    assert_eq!(Board::load_from(&path).unwrap().runs.len(), 1);
    assert_eq!(fs::read_to_string(&old).unwrap(), legacy);
    assert!(standard.export(&old).is_err());
    fs::write(&path, "broken").unwrap();
    assert!(Board::load_from(&path).is_err());
}

#[test]
fn extreme_shares_require_the_new_suite_and_legacy_shares_still_round_trip() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(HISTORY);
    let share = dir.path().join("share.json");
    let mut board = Board::load_from(&path).unwrap();
    for (preset, version, wrong) in [
        (Preset::Ultra, Suite::V2, Suite::V3),
        (Preset::Extreme, Suite::V3, Suite::V2),
    ] {
        let mut run = reference();
        run.preset = preset;
        run.export(&share).unwrap();
        let mut data: serde_json::Value =
            serde_json::from_slice(&fs::read(&share).unwrap()).unwrap();
        assert_eq!(data["suite"], serde_json::json!(version));
        data["suite"] = serde_json::json!(wrong);
        fs::write(&share, data.to_string()).unwrap();
        assert!(board.import(&share).is_err());
        run.export(&share).unwrap();
        board.import(&share).unwrap();
        assert!(board.runs[0].imported);
        assert_eq!(board.runs[0].preset, preset);
    }
    let bad = serde_json::json!({"suite": Suite::V2, "runs": board.runs});
    let other = tempdir().unwrap();
    fs::write(other.path().join(LEGACY_HISTORY), bad.to_string()).unwrap();
    assert!(Board::load_from(&other.path().join(HISTORY)).is_err());
}

#[test]
fn invalid_outliers_cannot_hide_behind_a_valid_median() {
    for invalid in [0., f64::NAN, f64::INFINITY, 0.000_000_1, 10_001.] {
        let mut run = reference();
        run.passes = vec![BASE.map(Some); 3];
        run.passes[1][7] = Some(invalid * BASE[7]);
        run.summarize();
        assert!(run.validate().is_err());
        assert_eq!(run.values[7], None);
        assert_eq!(run.consistency(7), None);
        assert_eq!(run.group(3), None);
        assert_eq!(run.group(0), Some(1000));
        assert_eq!(run.score(), None);
    }
}

#[test]
fn medians_and_stability_require_every_pass() {
    let mut run = reference();
    assert_eq!(run.consistency(0), None);
    run.passes = vec![BASE.map(Some); 5];
    for (pass, rate) in run.passes.iter_mut().zip([10., 8., 20., 6., 12.]) {
        pass[0] = Some(rate);
    }
    run.passes[3][1] = None;
    run.summarize();
    assert_eq!(run.values[0], Some(10.));
    assert_eq!(run.consistency(0), Some(30.));
    assert_eq!(run.values[1], None);
    assert_eq!(run.consistency(1), None);
    assert_eq!(run.consistency(10), None);
    assert_eq!(run.consistency(9), Some(100.));
    assert_eq!(run.score(), None);
}

#[test]
fn largest_supported_history_fits_the_reader_limit() {
    let mut run = reference();
    run.name = "🖥".repeat(48);
    run.cpu = "🖥".repeat(160);
    run.gpu = "🖥".repeat(160);
    run.at = 253_402_300_799;
    run.ram_gib = 1_048_576;
    run.passes = vec![[Some(0.035_987_654_321_012_34); 10]; 5];
    run.validate().unwrap();
    let board = Board {
        runs: vec![run; MAX_RUNS],
        ..Board::default()
    };
    let bytes = serde_json::to_vec_pretty(&board).unwrap();
    assert!(
        bytes.len() as u64 <= MAX_HISTORY_BYTES,
        "{} bytes",
        bytes.len()
    );
}

#[test]
fn exports_round_trip_and_imports_cannot_claim_local_origin() {
    let dir = tempdir().unwrap();
    let local = dir.path().join(HISTORY);
    let share = dir.path().join("friend.json");
    let mut run = reference();
    run.passes = vec![BASE.map(Some); 3];
    run.passes[0][0] = Some(3898.0547238551893);
    run.passes[1][0] = Some(3900.);
    run.passes[1][5] = None;
    run.summarize();
    run.export(&share).unwrap();
    assert!(run.export(&local).is_err());
    let mut board = Board::load_from(&local).unwrap();
    board.import(&share).unwrap();
    let mut loaded = Board::load_from(&local).unwrap();
    assert_eq!(loaded.runs[0].name, "Lin");
    assert!(loaded.runs[0].imported);
    assert_eq!(loaded.runs[0].passes, run.passes);
    assert_eq!(loaded.runs[0].values[0], Some(3900.));
    assert_eq!(loaded.runs[0].values[5], None);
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
    let valid = serde_json::json!({"suite": Suite::V2, "run": run});
    for (field, invalid) in [
        ("name", serde_json::json!("Alice\nBob")),
        ("cpu", serde_json::json!("x".repeat(161))),
        ("at", serde_json::json!(0)),
        ("ram_gib", serde_json::json!(u32::MAX)),
        ("score", serde_json::json!(999999)),
        ("values", serde_json::json!(BASE)),
        ("preset", serde_json::json!("720p")),
        ("selected", serde_json::json!(vec![false; 10])),
        ("passes", serde_json::json!(vec![BASE; 2])),
        ("passes", serde_json::json!(vec![BASE; 7])),
        ("passes", serde_json::json!(vec![vec![None::<f64>; 10]; 3])),
    ] {
        let mut data = valid.clone();
        data["run"][field] = invalid;
        fs::write(&share, data.to_string()).unwrap();
        assert!(board.import(&share).is_err(), "{field}");
    }
    for data in [
        valid
            .to_string()
            .replace("benchwiz-hardware-v2", "benchwiz-hardware-v1"),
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
fn exports_cannot_replace_either_suite_history_or_locks() {
    let dir = tempdir().unwrap();
    let run = reference();
    for file in [
        "history-v1.json",
        "history-v2-debug.json",
        "HISTORY-V3.JSON",
        "advanced-v1.json",
        "ADVANCED-V1-DEBUG.JSON",
        "advanced.lock",
        LOCK,
        SESSION,
    ] {
        let path = dir.path().join(file);
        fs::write(&path, "original").unwrap();
        assert!(run.export(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"original");
    }
    for alias in ["advanced.lock. ", "hardware.lock:stream", "history.lock."] {
        assert!(check_export_path(&dir.path().join(alias)).is_err());
    }
}

#[test]
fn oversized_serialized_data_cannot_replace_readable_history() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(HISTORY);
    let mut board = Board::load_from(&path).unwrap();
    board.add(reference()).unwrap();
    let original = fs::read(&path).unwrap();
    let limit = original.len() as u64;
    board.runs.push(reference());
    assert!(save(&path, &board, limit).is_err());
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

#[test]
fn new_names_with_direction_marks_are_refused_and_saved_ones_still_load() {
    let mut run = reference();
    run.name = "Lin\u{200f}".into();
    assert!(run.validate().is_err());

    let folder = tempdir().unwrap();
    let path = folder.path().join("history.json");
    let board = Board {
        runs: vec![run],
        ..Board::default()
    };
    std::fs::write(&path, serde_json::to_vec_pretty(&board).unwrap()).unwrap();
    assert_eq!(Board::load_from(&path).unwrap().runs[0].name, "Lin");
}

use serde_json::Value;
use std::fs;
use std::process::{Command, Output};

const BENCHWIZ: &str = env!("CARGO_BIN_EXE_benchwiz");

fn run(arguments: &[&str]) -> Output {
    Command::new(BENCHWIZ).args(arguments).output().unwrap()
}

fn report(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn timing_an_executable_emits_only_recorded_samples() {
    let result = report(run(&[
        "run",
        "--warmup",
        "1",
        "--repeat",
        "3",
        "--json",
        "--",
        BENCHWIZ,
        "--version",
    ]));
    assert_eq!(result["schema_version"], 1);
    assert_eq!(result["mode"], "run");
    assert_eq!(result["warmup"], 1);
    assert_eq!(result["repeat"], 3);
    let benchmarks = result["benchmarks"].as_array().unwrap();
    assert_eq!(benchmarks.len(), 1);
    let bench = &benchmarks[0];
    let samples = bench["samples_ns"].as_array().unwrap();
    assert_eq!(samples.len(), 3);
    let mut sorted: Vec<_> = samples
        .iter()
        .map(|value| value.as_u64().unwrap())
        .collect();
    sorted.sort_unstable();
    assert_eq!(
        bench["statistics"]["median_ns"].as_f64().unwrap(),
        sorted[1] as f64
    );
    assert_eq!(bench["statistics"]["min_ns"], sorted[0]);
    assert_eq!(bench["statistics"]["max_ns"], sorted[2]);
    assert!(bench.get("relative_to_first").is_none());
}

#[test]
fn comparison_reports_a_ratio_and_samples_in_argument_order() {
    let result = report(run(&[
        "compare",
        "--warmup",
        "0",
        "--repeat",
        "2",
        "--json",
        "--",
        BENCHWIZ,
        "--help",
        ":::",
        BENCHWIZ,
        "--version",
    ]));
    assert_eq!(result["mode"], "compare");
    let cases = result["benchmarks"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    assert!(cases[0]["label"].as_str().unwrap().ends_with("\"--help\""));
    assert!(
        cases[1]["label"]
            .as_str()
            .unwrap()
            .ends_with("\"--version\"")
    );
    assert_eq!(cases[0]["samples_ns"].as_array().unwrap().len(), 2);
    assert_eq!(cases[1]["samples_ns"].as_array().unwrap().len(), 2);
    assert_eq!(cases[0]["relative_to_first"], 1.0);
    let first = cases[0]["statistics"]["median_ns"].as_f64().unwrap();
    let second = cases[1]["statistics"]["median_ns"].as_f64().unwrap();
    assert!((cases[1]["relative_to_first"].as_f64().unwrap() - second / first).abs() < 1e-10);
}

#[test]
fn command_arguments_are_literal_and_child_failed_reports_stay_empty() {
    let directory = tempfile::tempdir().unwrap();
    let literal_path = directory.path().join("literal & [argument]");
    fs::create_dir(&literal_path).unwrap();
    report(run(&[
        "run",
        "--warmup",
        "0",
        "--repeat",
        "1",
        "--json",
        "--",
        BENCHWIZ,
        "io",
        "--directory",
        literal_path.to_str().unwrap(),
        "--size-mib",
        "1",
        "--warmup",
        "0",
        "--repeat",
        "1",
    ]));
    assert_eq!(fs::read_dir(literal_path).unwrap().count(), 0);

    let failed = run(&[
        "run",
        "--warmup",
        "1",
        "--repeat",
        "1",
        "--json",
        "--",
        BENCHWIZ,
        "unknown-subcommand",
    ]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(failed.stdout.is_empty());
    let error = String::from_utf8(failed.stderr).unwrap();
    assert!(error.contains("failed in warmup 1"));
    assert!(error.contains("exit status"));

    let missing = run(&[
        "run",
        "--warmup",
        "0",
        "--repeat",
        "1",
        "--",
        "benchwiz-nonexistent-983522",
    ]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("failed in sample 1"));
}

#[test]
fn bad_ranges_and_comparison_syntax_fail_before_sampling() {
    let zero = run(&["run", "--repeat", "0", "--", BENCHWIZ]);
    assert_eq!(zero.status.code(), Some(2));
    let too_large = run(&["io", "--size-mib", "257"]);
    assert_eq!(too_large.status.code(), Some(2));
    let without_separator = run(&["run", BENCHWIZ, "--version"]);
    assert_eq!(without_separator.status.code(), Some(2));
    let empty_command = run(&["compare", "--json", "--", BENCHWIZ, ":::", ":::", BENCHWIZ]);
    assert_eq!(empty_command.status.code(), Some(2));
    assert!(empty_command.stdout.is_empty());
    assert!(String::from_utf8_lossy(&empty_command.stderr).contains("separated by :::"));
}

#[test]
fn io_preserves_existing_entries_and_removes_its_file() {
    let directory = tempfile::tempdir().unwrap();
    let existing = directory.path().join("existing.txt");
    fs::write(&existing, b"preserve me").unwrap();
    let result = report(run(&[
        "io",
        "--directory",
        directory.path().to_str().unwrap(),
        "--size-mib",
        "1",
        "--warmup",
        "1",
        "--repeat",
        "2",
        "--json",
    ]));
    assert_eq!(result["mode"], "io");
    let cases = result["benchmarks"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    for bench in cases {
        assert_eq!(bench["bytes_per_sample"], 1_048_576);
        assert_eq!(bench["samples_ns"].as_array().unwrap().len(), 2);
    }
    assert_eq!(fs::read(&existing).unwrap(), b"preserve me");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    let refused = run(&[
        "io",
        "--directory",
        existing.to_str().unwrap(),
        "--size-mib",
        "1",
        "--json",
    ]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("cannot create a temporary file"));
    assert_eq!(fs::read(existing).unwrap(), b"preserve me");
}

#[cfg(unix)]
#[test]
fn executable_text_without_a_shebang_is_not_run_through_a_shell() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("plain-text");
    let marker = directory.path().join("marker");
    fs::write(&script, b"touch \"$1\"\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let failed = run(&[
        "run",
        "--warmup",
        "0",
        "--repeat",
        "1",
        "--",
        script.to_str().unwrap(),
        marker.to_str().unwrap(),
    ]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(!marker.exists());
    let lookup = Command::new(env!("CARGO_BIN_EXE_benchwiz"))
        .env("PATH", directory.path())
        .args(["run", "--warmup", "0", "--repeat", "1", "--", "plain-text"])
        .arg(&marker)
        .output()
        .unwrap();
    assert_eq!(lookup.status.code(), Some(1));
    assert!(!marker.exists());
}

#[cfg(target_os = "linux")]
#[test]
fn io_on_a_memory_filesystem_says_it_is_not_a_disk() {
    let directory = tempfile::tempdir_in("/dev/shm").unwrap();
    let result = report(run(&[
        "io",
        "--directory",
        directory.path().to_str().unwrap(),
        "--size-mib",
        "1",
        "--warmup",
        "0",
        "--repeat",
        "1",
        "--json",
    ]));
    for bench in result["benchmarks"].as_array().unwrap() {
        let label = bench["label"].as_str().unwrap();
        assert!(label.ends_with("(in memory, not a disk)"), "{label}");
    }
}

#[cfg(windows)]
#[test]
fn windows_program_names_with_a_dot_need_no_exe_extension() {
    let directory = tempfile::tempdir().unwrap();
    fs::copy(BENCHWIZ, directory.path().join("tool3.12.exe")).unwrap();
    let program = directory.path().join("tool3.12");
    report(run(&[
        "run",
        "--warmup",
        "0",
        "--repeat",
        "1",
        "--json",
        "--",
        program.to_str().unwrap(),
        "--version",
    ]));
}

#[cfg(windows)]
#[test]
fn windows_batch_scripts_are_rejected_without_invoking_cmd() {
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("unwanted.CmD");
    let marker = directory.path().join("marker");
    fs::write(&script, b"@echo changed > \"%~1\"\r\n").unwrap();
    let failed = run(&[
        "run",
        "--warmup",
        "0",
        "--repeat",
        "1",
        "--",
        script.to_str().unwrap(),
        marker.to_str().unwrap(),
    ]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("use a Windows executable"));
    assert!(!marker.exists());
}

#[test]
fn canonical_command_keeps_legacy_report_schema_and_both_cli_names() {
    let bwiz = env!("CARGO_BIN_EXE_bwiz");
    let help = Command::new(bwiz).arg("--help").output().unwrap();
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert!(help.status.success());
    assert!(help_text.contains("Usage: bwiz "));
    assert!(help_text.contains("bwiz desktop"));
    assert!(help_text.contains("bwiz compare"));
    let legacy_help = run(&["--help"]);
    assert!(String::from_utf8_lossy(&legacy_help.stdout).contains("Usage: benchwiz "));
    #[cfg(feature = "desktop")]
    {
        let desktop = Command::new(env!("CARGO_BIN_EXE_benchwiz-desktop"))
            .arg("--version")
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&desktop.stdout).trim(),
            concat!("benchwiz-desktop ", env!("CARGO_PKG_VERSION"))
        );
    }
    let noninteractive = Command::new(bwiz).output().unwrap();
    assert_eq!(noninteractive.status.code(), Some(2));

    let timed = Command::new(bwiz)
        .args([
            "command",
            "--warmup",
            "0",
            "--repeat",
            "1",
            "--json",
            "--",
            BENCHWIZ,
            "--version",
        ])
        .output()
        .unwrap();
    let result = report(timed);
    assert_eq!(result["schema_version"], 1);
    assert_eq!(result["mode"], "run");
    assert_eq!(
        result["benchmarks"][0]["samples_ns"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

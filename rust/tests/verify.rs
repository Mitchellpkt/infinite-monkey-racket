//! Verify rebuilds every finding's window and finds the text where the CSV
//! row says it is.

use hamlet_monkey::run::{self, Row, Settings};
use hamlet_monkey::verify;
use std::path::{Path, PathBuf};
use std::process::Command;

fn settings() -> Settings {
    Settings {
        total_chars: 3_000_000,
        window_size: 250_000,
        starting_seed: 0,
        min_run_words: 2,
        min_word_length: 3,
    }
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "hamlet-monkey-verify-it-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn rows(path: &Path) -> Vec<Row> {
    csv::Reader::from_path(path)
        .expect("open csv")
        .deserialize()
        .collect::<Result<Vec<Row>, _>>()
        .expect("deserialize rows")
}

fn verify_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_verify"))
}

#[test]
fn every_row_of_a_small_run_verifies() {
    let dir = scratch_dir("every-row");
    let out = dir.join("findings.csv");
    let output = run::generate_and_search(settings(), 4, &out).expect("run succeeds");
    let rows = rows(&out);
    assert!(!rows.is_empty(), "fixture should report findings");
    assert_eq!(rows.len(), output.summary.finding_count);
    let windows = dir.join("windows");
    for (index, row) in rows.iter().enumerate() {
        let verified = verify::verify_row(row, &windows)
            .unwrap_or_else(|err| panic!("row {} failed to verify: {err}", index + 1));
        assert!(
            verified.window_path.exists(),
            "row {} did not save its window",
            index + 1
        );
        assert!(
            verified.context.contains(&format!(">>{}<<", row.text)),
            "row {} context does not mark the finding: {}",
            index + 1,
            verified.context
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn verify_cli_checks_a_row_and_saves_its_window() {
    let dir = scratch_dir("cli-row");
    let out = dir.join("findings.csv");
    run::generate_and_search(settings(), 2, &out).expect("run succeeds");
    let rows = rows(&out);
    let first = &rows[0];
    let windows = dir.join("windows");

    let result = verify_bin()
        .args([
            "--findings",
            out.to_str().expect("utf-8 path"),
            "--row",
            "1",
            "--out-dir",
            windows.to_str().expect("utf-8 path"),
        ])
        .output()
        .expect("run verify");
    assert!(
        result.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8_lossy(&result.stdout);
    let expected = windows.join(format!("window-seed{}.txt", first.seed));
    assert!(
        stdout.contains(&format!("Saved: {}", expected.display())),
        "unexpected output: {stdout}"
    );
    assert!(stdout.contains(&format!(">>{}<<", first.text)));
    let text = std::fs::read_to_string(&expected).expect("read saved window");
    assert_eq!(text.len() as u64, first.window_chars);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn verify_cli_fails_when_the_row_is_wrong() {
    let dir = scratch_dir("cli-bad-row");
    let out = dir.join("findings.csv");
    run::generate_and_search(settings(), 2, &out).expect("run succeeds");
    let rows = rows(&out);
    let windows = dir.join("windows");

    let missing = verify_bin()
        .args([
            "--findings",
            out.to_str().expect("utf-8 path"),
            "--row",
            &(rows.len() + 1).to_string(),
            "--out-dir",
            windows.to_str().expect("utf-8 path"),
        ])
        .output()
        .expect("run verify");
    assert!(!missing.status.success());
    assert!(
        String::from_utf8_lossy(&missing.stderr).contains("has no data row"),
        "unexpected error: {}",
        String::from_utf8_lossy(&missing.stderr)
    );

    let zero = verify_bin()
        .args([
            "--findings",
            out.to_str().expect("utf-8 path"),
            "--row",
            "0",
            "--out-dir",
            windows.to_str().expect("utf-8 path"),
        ])
        .output()
        .expect("run verify");
    assert!(!zero.status.success());

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn verify_cli_rejects_a_row_whose_text_does_not_match() {
    let dir = scratch_dir("cli-mismatch");
    let out = dir.join("findings.csv");
    run::generate_and_search(settings(), 2, &out).expect("run succeeds");
    let rows = rows(&out);

    let original = std::fs::read_to_string(&out).expect("read csv");
    let tampered = original.replacen(&rows[0].text, "not the recorded text", 1);
    assert_ne!(tampered, original);
    std::fs::write(&out, tampered).expect("write csv");

    let windows = dir.join("windows");
    let result = verify_bin()
        .args([
            "--findings",
            out.to_str().expect("utf-8 path"),
            "--row",
            "1",
            "--out-dir",
            windows.to_str().expect("utf-8 path"),
        ])
        .output()
        .expect("run verify");
    assert!(!result.status.success(), "mismatch must exit nonzero");
    assert!(
        windows
            .join(format!("window-seed{}.txt", rows[0].seed))
            .exists(),
        "the window is saved even when the finding does not match"
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn verify_cli_saves_a_window_from_its_seed() {
    let dir = scratch_dir("cli-seed");
    let result = verify_bin()
        .args([
            "--seed",
            "42",
            "--window-chars",
            "5000",
            "--out-dir",
            dir.to_str().expect("utf-8 path"),
        ])
        .output()
        .expect("run verify");
    assert!(
        result.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let path = dir.join("window-seed42.txt");
    let text = std::fs::read_to_string(&path).expect("read window");
    assert_eq!(text, hamlet_monkey::window::window_text(42, 5_000));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn verify_cli_needs_a_source_of_windows() {
    let result = verify_bin().output().expect("run verify");
    assert!(!result.status.success(), "no arguments must exit nonzero");
}

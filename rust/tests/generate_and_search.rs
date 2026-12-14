//! End-to-end checks for the generated files.

use hamlet_monkey::run::{self, Row, Settings, Summary};
use std::path::{Path, PathBuf};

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
    let dir = std::env::temp_dir().join(format!("hamlet-monkey-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn run_to(dir: &Path, settings: Settings, num_workers: usize) -> (PathBuf, PathBuf) {
    let out = dir.join("findings.csv");
    run::generate_and_search(settings, num_workers, &out).expect("run succeeds");
    let summary = run::summary_path(&out);
    (out, summary)
}

fn bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).expect("read output")
}

fn rows_from_csv(path: &Path) -> Vec<Row> {
    csv::Reader::from_path(path)
        .expect("open csv")
        .deserialize()
        .collect::<Result<Vec<Row>, _>>()
        .expect("deserialize rows")
}

fn summary_from_json(path: &Path) -> Summary {
    serde_json::from_slice(&bytes(path)).expect("parse summary")
}

#[test]
fn one_and_four_workers_write_identical_files() {
    let dir = scratch_dir("workers");
    let one_dir = dir.join("one");
    let four_dir = dir.join("four");
    for path in [&one_dir, &four_dir] {
        std::fs::create_dir_all(path).expect("subdir");
    }
    let (csv_one, json_one) = run_to(&one_dir, settings(), 1);
    let (csv_four, json_four) = run_to(&four_dir, settings(), 4);
    assert_eq!(bytes(&csv_one), bytes(&csv_four));
    assert_eq!(bytes(&json_one), bytes(&json_four));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn csv_round_trips_with_header_and_quoting() {
    let dir = scratch_dir("roundtrip");
    let (csv_path, json_path) = run_to(&dir, settings(), 2);

    let text = std::fs::read_to_string(&csv_path).expect("read csv");
    assert!(text.starts_with(
        "char_length,word_count,kind,text,seed,window_index,window_chars,offset,global_offset\n"
    ));
    let rows = rows_from_csv(&csv_path);
    assert!(!rows.is_empty());
    let summary = summary_from_json(&json_path);
    assert_eq!(summary.finding_count, rows.len());
    for row in &rows {
        assert_eq!(row.char_length, row.text.len());
        assert!(row.offset + row.char_length as u64 <= row.window_chars);
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn csv_is_sorted_longest_first() {
    let dir = scratch_dir("sort");
    let (csv_path, _) = run_to(&dir, settings(), 3);
    let rows = rows_from_csv(&csv_path);
    for pair in rows.windows(2) {
        let (left, right) = (&pair[0], &pair[1]);
        assert!(left.char_length >= right.char_length);
        if left.char_length == right.char_length {
            assert!(left.word_count >= right.word_count);
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn csv_keeps_its_header_when_nothing_is_found() {
    let dir = scratch_dir("empty");
    let settings = Settings {
        min_run_words: 50,
        min_word_length: 40,
        ..settings()
    };
    let (csv_path, json_path) = run_to(&dir, settings, 2);
    let text = std::fs::read_to_string(&csv_path).expect("read csv");
    assert_eq!(
        text,
        "char_length,word_count,kind,text,seed,window_index,window_chars,offset,global_offset\n"
    );
    assert_eq!(summary_from_json(&json_path).finding_count, 0);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn summary_records_settings_and_totals() {
    let dir = scratch_dir("summary");
    let settings = settings();
    let (_, json_path) = run_to(&dir, settings, 2);
    let summary = summary_from_json(&json_path);
    assert_eq!(summary.settings, settings);
    assert_eq!(summary.window_count, 12);
    assert!(summary.totals.words > 0);
    assert_eq!(
        summary
            .matches_by_length
            .values()
            .map(|stats| stats.total_matches)
            .sum::<u64>(),
        summary.totals.matches.values().sum::<u64>()
    );
    assert!(summary.report().contains("Total number of words:"));
    std::fs::remove_dir_all(&dir).ok();
}

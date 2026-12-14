//! A full run: split the character count into seeded windows, scan them in
//! parallel, and write the sorted findings CSV plus the totals summary.
//!
//! The output depends only on the settings, never on the worker count: windows
//! are independent, per-window totals merge commutatively, and findings are
//! sorted by a total order. `num_workers` is therefore a parameter of the run
//! and not part of the recorded settings.

use crate::scanner::{self, FindingKind, Thresholds, Totals};
use crate::window::WindowChars;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

pub const CRATE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Run settings, exactly as written to the summary file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub total_chars: u64,
    pub window_size: u64,
    pub starting_seed: u64,
    pub min_run_words: usize,
    pub min_word_length: usize,
}

impl Settings {
    /// Thresholds this run reports findings with.
    pub fn thresholds(&self) -> Thresholds {
        Thresholds {
            min_run_words: self.min_run_words,
            min_word_length: self.min_word_length,
        }
    }

    /// Number of windows the character count splits into.
    pub fn window_count(&self) -> u64 {
        self.total_chars.div_ceil(self.window_size)
    }

    /// Rejects settings that cannot describe a run.
    pub fn validate(&self) -> Result<(), String> {
        if self.total_chars == 0 {
            return Err("--total-chars must be greater than zero".to_string());
        }
        if self.window_size == 0 {
            return Err("--window-size must be greater than zero".to_string());
        }
        if self.min_run_words == 0 {
            return Err("--min-run-words must be greater than zero".to_string());
        }
        if self.min_word_length == 0 {
            return Err("--min-word-length must be greater than zero".to_string());
        }
        let last_index = self.window_count() - 1;
        if self.starting_seed.checked_add(last_index).is_none() {
            return Err(format!(
                "--starting-seed {} plus {last_index} window indices overflows a 64-bit seed",
                self.starting_seed
            ));
        }
        Ok(())
    }

    /// Seed and length of window `index`; the last window may be shorter.
    pub fn window(&self, index: u64) -> (u64, u64) {
        let consumed = index * self.window_size;
        let len = (self.total_chars - consumed).min(self.window_size);
        (self.starting_seed + index, len)
    }
}

/// One CSV row, serialized in field order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub char_length: usize,
    pub word_count: usize,
    pub kind: FindingKind,
    pub text: String,
    pub seed: u64,
    pub window_index: u64,
    pub window_chars: u64,
    pub offset: u64,
    pub global_offset: u64,
}

/// Totals for one word length across the run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LengthStats {
    pub unique_words: u64,
    pub total_matches: u64,
}

/// Sidecar file holding everything that is not a CSV row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub crate_version: String,
    pub settings: Settings,
    pub window_count: u64,
    pub finding_count: usize,
    pub totals: Totals,
    pub matches_by_length: BTreeMap<usize, LengthStats>,
}

impl Summary {
    fn build(settings: Settings, totals: Totals, finding_count: usize) -> Self {
        let mut matches_by_length: BTreeMap<usize, LengthStats> = BTreeMap::new();
        for (word, count) in &totals.matches {
            let entry = matches_by_length.entry(word.len()).or_default();
            entry.unique_words += 1;
            entry.total_matches += count;
        }
        Self {
            crate_version: CRATE_VERSION.to_string(),
            settings,
            window_count: settings.window_count(),
            finding_count,
            totals,
            matches_by_length,
        }
    }

    /// The report the Racket programs print, rebuilt from the merged totals.
    pub fn report(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Number of generated characters (k): {}",
            self.settings.total_chars
        );
        let _ = writeln!(out, "Total number of words: {}", self.totals.words);
        let _ = writeln!(
            out,
            "Number of unique words in the Hamlet dictionary: {}",
            scanner::dictionary().len()
        );
        let _ = writeln!(
            out,
            "Number of unique matched words: {}",
            self.totals.matches.len()
        );
        let total_matches: u64 = self.totals.matches.values().sum();
        let _ = writeln!(
            out,
            "Total number of matches (including repetitions): {total_matches}"
        );
        let _ = writeln!(out);
        let _ = writeln!(out, "Matches by word length:");
        for (length, stats) in &self.matches_by_length {
            let _ = writeln!(
                out,
                "  {length} letters: {} unique words, {} total matches",
                stats.unique_words, stats.total_matches
            );
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "Run counts by length:");
        for (length, count) in &self.totals.run_counts {
            let _ = writeln!(out, "  {length}-word runs: {count}");
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "Longest run:");
        if self.totals.longest_run_words == 0 {
            let _ = writeln!(out, "No run of two or more consecutive words found.");
        } else {
            let _ = writeln!(out, "Length: {} words", self.totals.longest_run_words);
            let _ = writeln!(out, "{}", self.totals.longest_run);
        }
        out
    }
}

/// Everything a finished run produced in memory.
pub struct RunOutput {
    pub summary: Summary,
    pub rows: Vec<Row>,
}

/// Runs every window with `num_workers` threads, then writes `<out>` and
/// `<out>.summary.json`.
pub fn generate_and_search(
    settings: Settings,
    num_workers: usize,
    out: &Path,
) -> Result<RunOutput, Box<dyn std::error::Error>> {
    let output = execute(settings, num_workers)?;
    write_csv(out, &output.rows)?;
    write_summary(&summary_path(out), &output.summary)?;
    Ok(output)
}

/// Path of the sidecar summary for a findings file.
pub fn summary_path(out: &Path) -> std::path::PathBuf {
    let mut name = out.as_os_str().to_os_string();
    name.push(".summary.json");
    std::path::PathBuf::from(name)
}

/// Scans every window with `num_workers` threads and returns the rows still
/// unsorted.
pub fn execute(
    settings: Settings,
    num_workers: usize,
) -> Result<RunOutput, Box<dyn std::error::Error>> {
    if num_workers == 0 {
        return Err("--num-workers must be greater than zero".into());
    }
    settings.validate()?;
    let thresholds = settings.thresholds();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(num_workers)
        .build()?;
    let window_count = settings.window_count();
    let merged = pool.install(|| {
        (0..window_count)
            .into_par_iter()
            .fold(Accumulator::default, |mut acc, index| {
                acc.add_window(&settings, &thresholds, index);
                acc
            })
            .reduce(Accumulator::default, Accumulator::merge)
    });
    let mut rows = merged.rows;
    sort_rows(&mut rows);
    let summary = Summary::build(settings, merged.totals, rows.len());
    Ok(RunOutput { summary, rows })
}

#[derive(Default)]
struct Accumulator {
    totals: Totals,
    rows: Vec<Row>,
}

impl Accumulator {
    fn add_window(&mut self, settings: &Settings, thresholds: &Thresholds, index: u64) {
        let (seed, len) = settings.window(index);
        let scan = scanner::scan_window(WindowChars::new(seed, len as usize), thresholds);
        let global_base = index * settings.window_size;
        self.rows.reserve(scan.findings.len());
        for finding in scan.findings {
            self.rows.push(Row {
                char_length: finding.char_length,
                word_count: finding.word_count,
                kind: finding.kind,
                text: finding.text,
                seed,
                window_index: index,
                window_chars: len,
                offset: finding.offset as u64,
                global_offset: global_base + finding.offset as u64,
            });
        }
        self.totals.merge(scan.totals);
    }

    fn merge(mut self, other: Self) -> Self {
        self.totals.merge(other.totals);
        self.rows.extend(other.rows);
        self
    }
}

fn kind_rank(kind: FindingKind) -> u8 {
    match kind {
        FindingKind::Run => 0,
        FindingKind::Word => 1,
    }
}

/// Longest findings first, with every tie broken so the order is total.
pub fn sort_rows(rows: &mut [Row]) {
    rows.sort_by(|a, b| {
        b.char_length
            .cmp(&a.char_length)
            .then_with(|| b.word_count.cmp(&a.word_count))
            .then_with(|| a.seed.cmp(&b.seed))
            .then_with(|| a.offset.cmp(&b.offset))
            .then_with(|| kind_rank(a.kind).cmp(&kind_rank(b.kind)))
    });
}

/// Field names of a CSV row, in `Row` field order.
pub const ROW_HEADER: [&str; 9] = [
    "char_length",
    "word_count",
    "kind",
    "text",
    "seed",
    "window_index",
    "window_chars",
    "offset",
    "global_offset",
];

fn write_csv(path: &Path, rows: &[Row]) -> Result<(), Box<dyn std::error::Error>> {
    // The header is written up front so an empty run still yields a readable CSV.
    let mut writer = csv::WriterBuilder::new()
        .has_headers(false)
        .from_path(path)?;
    writer.write_record(ROW_HEADER)?;
    for row in rows {
        writer.serialize(row)?;
    }
    writer.flush()?;
    Ok(())
}

fn write_summary(path: &Path, summary: &Summary) -> Result<(), Box<dyn std::error::Error>> {
    let json = serde_json::to_string_pretty(summary)?;
    std::fs::write(path, json + "\n")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(total_chars: u64, window_size: u64) -> Settings {
        Settings {
            total_chars,
            window_size,
            starting_seed: 0,
            min_run_words: 2,
            min_word_length: 3,
        }
    }

    fn execute_rows(settings: Settings, num_workers: usize) -> RunOutput {
        execute(settings, num_workers).expect("run succeeds")
    }

    #[test]
    fn one_and_four_workers_agree() {
        let one = execute_rows(settings(3_000_000, 250_000), 1);
        let four = execute_rows(settings(3_000_000, 250_000), 4);
        assert_eq!(one.rows, four.rows);
        assert_eq!(one.summary, four.summary);
        assert!(!one.rows.is_empty(), "fixture should report findings");
    }

    #[test]
    fn windows_follow_the_seed_scheme() {
        let sample = settings(3_000_000, 250_000);
        assert_eq!(sample.window(0), (0, 250_000));
        assert_eq!(sample.window(11), (11, 250_000));
        assert_eq!(settings(2_500_000, 1_000_000).window(2), (2, 500_000));
    }

    #[test]
    fn rows_are_sorted_longest_first() {
        let output = execute_rows(settings(2_000_000, 200_000), 3);
        sort_rows(&mut output.rows.clone());
        for pair in output.rows.windows(2) {
            let left = &pair[0];
            let right = &pair[1];
            let ordered = (right.char_length, right.word_count)
                <= (left.char_length, left.word_count)
                && (left.char_length != right.char_length
                    || left.word_count != right.word_count
                    || left.seed < right.seed
                    || (left.seed == right.seed && left.offset < right.offset));
            assert!(ordered, "rows out of order: {left:?} then {right:?}");
        }
    }

    #[test]
    fn global_offset_tracks_window_position() {
        let output = execute_rows(settings(1_000_000, 100_000), 2);
        for row in &output.rows {
            assert_eq!(row.global_offset, row.window_index * 100_000 + row.offset);
            assert_eq!(row.seed, row.window_index);
        }
    }

    #[test]
    fn validate_rejects_bad_settings() {
        assert!(settings(0, 1_000).validate().is_err());
        assert!(settings(1_000, 0).validate().is_err());
        let overflow = Settings {
            starting_seed: u64::MAX,
            ..settings(2_000, 1_000)
        };
        assert!(overflow.validate().is_err());
        assert!(settings(1_000, 1_000).validate().is_ok());
        assert!(execute(settings(1_000, 1_000), 0).is_err());
    }
}

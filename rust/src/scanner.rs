//! Scans one window's characters into words, matches, runs and findings.
//!
//! Word boundaries are single spaces; consecutive spaces produce no empty word.
//! A run is a maximal stretch of consecutive dictionary matches and is recorded
//! in the totals at length two or more, as `hamlet-runs-6.rkt` does. Findings
//! are the subset the caller asks for: runs of at least `min_run_words` words
//! and single matched words of at least `min_word_length` letters, the latter
//! listed even when the word also sits inside a qualifying run.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

const WORD_LIST: &str = include_str!("../../hamlet-words.txt");

/// The Hamlet dictionary, built once from the embedded word list.
pub fn dictionary() -> &'static HashSet<&'static str> {
    static DICTIONARY: OnceLock<HashSet<&'static str>> = OnceLock::new();
    DICTIONARY.get_or_init(|| {
        WORD_LIST
            .lines()
            .map(|line| line.trim())
            .filter(|word| !word.is_empty())
            .collect()
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingKind {
    Run,
    Word,
}

/// One reported hit, positioned by its 0-based start offset inside its window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub kind: FindingKind,
    pub text: String,
    pub word_count: usize,
    pub char_length: usize,
    pub offset: usize,
}

impl Finding {
    /// Builds a finding from consecutive words and their window offsets. The
    /// text is the exact window span, keeping every space between the words,
    /// so it equals the characters at `offset` that `verify` regenerates.
    fn from_words(kind: FindingKind, words: &[(&str, usize)]) -> Self {
        let offset = words[0].1;
        let mut text = String::new();
        for &(word, word_offset) in words {
            while offset + text.len() < word_offset {
                text.push(' ');
            }
            text.push_str(word);
        }
        Self {
            kind,
            char_length: text.len(),
            text,
            word_count: words.len(),
            offset,
        }
    }
}

/// Thresholds that decide which hits become findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thresholds {
    pub min_run_words: usize,
    pub min_word_length: usize,
}

/// A window's aggregate counts, mergeable across windows in any order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    /// Every word, matched or not.
    pub words: u64,
    /// Occurrences of each matched word.
    pub matches: BTreeMap<String, u64>,
    /// Number of runs of each length, counting runs of two or more.
    pub run_counts: BTreeMap<usize, u64>,
    /// The longest run found, its words joined by spaces.
    pub longest_run: String,
    pub longest_run_words: usize,
}

impl Totals {
    /// Folds `other` into `self`. The result does not depend on merge order:
    /// counts add, and the longest run breaks ties by the smaller text.
    pub fn merge(&mut self, other: Totals) {
        self.words += other.words;
        for (word, count) in other.matches {
            *self.matches.entry(word).or_default() += count;
        }
        for (length, count) in other.run_counts {
            *self.run_counts.entry(length).or_default() += count;
        }
        let take_other = other.longest_run_words > self.longest_run_words
            || (other.longest_run_words == self.longest_run_words
                && other.longest_run < self.longest_run);
        if take_other {
            self.longest_run = other.longest_run;
            self.longest_run_words = other.longest_run_words;
        }
    }
}

/// One window's totals plus the findings that cross the thresholds.
#[derive(Debug, Clone, Default)]
pub struct WindowScan {
    pub totals: Totals,
    pub findings: Vec<Finding>,
}

/// Scans `chars` as one window. Words, runs and offsets are all window-local.
pub fn scan_window(chars: impl Iterator<Item = u8>, thresholds: &Thresholds) -> WindowScan {
    let dictionary = dictionary();
    let mut scan = WindowScan::default();
    let mut current = Vec::new();
    let mut word_start = 0usize;
    let mut run: Vec<String> = Vec::new();
    let mut run_offsets: Vec<usize> = Vec::new();

    for (offset, byte) in chars.enumerate() {
        if byte == b' ' {
            if !current.is_empty() {
                let word =
                    String::from_utf8(std::mem::take(&mut current)).expect("window text is ASCII");
                take_word(
                    &word,
                    word_start,
                    dictionary,
                    thresholds,
                    &mut scan,
                    &mut run,
                    &mut run_offsets,
                );
            }
        } else {
            if current.is_empty() {
                word_start = offset;
            }
            current.push(byte);
        }
    }
    if !current.is_empty() {
        let word = String::from_utf8(std::mem::take(&mut current)).expect("window text is ASCII");
        take_word(
            &word,
            word_start,
            dictionary,
            thresholds,
            &mut scan,
            &mut run,
            &mut run_offsets,
        );
    }
    flush_run(&mut run, &mut scan, &mut run_offsets, thresholds);
    scan
}

#[allow(clippy::too_many_arguments)]
fn take_word(
    word: &str,
    offset: usize,
    dictionary: &HashSet<&str>,
    thresholds: &Thresholds,
    scan: &mut WindowScan,
    run: &mut Vec<String>,
    run_offsets: &mut Vec<usize>,
) {
    scan.totals.words += 1;
    if !dictionary.contains(word) {
        flush_run(run, scan, run_offsets, thresholds);
        return;
    }
    *scan.totals.matches.entry(word.to_string()).or_default() += 1;
    run.push(word.to_string());
    run_offsets.push(offset);
    if word.len() >= thresholds.min_word_length {
        let finding = Finding::from_words(FindingKind::Word, &[(word, offset)]);
        scan.findings.push(finding);
    }
}

fn flush_run(
    run: &mut Vec<String>,
    scan: &mut WindowScan,
    run_offsets: &mut Vec<usize>,
    thresholds: &Thresholds,
) {
    let length = run.len();
    if length < 2 {
        run.clear();
        run_offsets.clear();
        return;
    }
    *scan.totals.run_counts.entry(length).or_default() += 1;
    if length > scan.totals.longest_run_words
        || (length == scan.totals.longest_run_words && run.join(" ") < scan.totals.longest_run)
    {
        scan.totals.longest_run_words = length;
        scan.totals.longest_run = run.join(" ");
    }
    if length >= thresholds.min_run_words {
        let words: Vec<(&str, usize)> = run
            .iter()
            .map(String::as_str)
            .zip(run_offsets.iter().copied())
            .collect();
        scan.findings
            .push(Finding::from_words(FindingKind::Run, &words));
    }
    run.clear();
    run_offsets.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: Thresholds = Thresholds {
        min_run_words: 3,
        min_word_length: 6,
    };

    fn scan(text: &str, thresholds: &Thresholds) -> WindowScan {
        scan_window(text.bytes(), thresholds)
    }

    fn findings(scan: &WindowScan, kind: FindingKind) -> Vec<&Finding> {
        scan.findings
            .iter()
            .filter(|finding| finding.kind == kind)
            .collect()
    }

    #[test]
    fn dictionary_loads_every_word() {
        assert_eq!(dictionary().len(), 4606);
        assert!(dictionary().contains("hamlet"));
        assert!(dictionary().contains("abate"));
    }

    #[test]
    fn consecutive_spaces_make_no_empty_word() {
        let scan = scan("as  se   i", &DEFAULT);
        assert_eq!(scan.totals.words, 3);
        assert_eq!(scan.totals.run_counts.get(&3), Some(&1));
    }

    #[test]
    fn offsets_point_at_the_start_of_each_finding() {
        let scan = scan(
            "zz king yy murderrrr",
            &Thresholds {
                min_run_words: 2,
                min_word_length: 4,
            },
        );
        let words = findings(&scan, FindingKind::Word);
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].text, "king");
        assert_eq!(words[0].offset, 3);
        assert_eq!(words[0].char_length, 4);
    }

    #[test]
    fn run_offsets_span_the_joined_words() {
        let scan = scan("xx as se i yy", &DEFAULT);
        let runs = findings(&scan, FindingKind::Run);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "as se i");
        assert_eq!(runs[0].offset, 3);
        assert_eq!(runs[0].char_length, 7);
        assert_eq!(runs[0].word_count, 3);
    }

    #[test]
    fn run_text_keeps_the_spaces_between_its_words() {
        let scan = scan("xx as  se i yy", &DEFAULT);
        let runs = findings(&scan, FindingKind::Run);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "as  se i");
        assert_eq!(runs[0].offset, 3);
        assert_eq!(runs[0].char_length, 8);
        assert_eq!(runs[0].word_count, 3);
    }

    #[test]
    fn run_ending_at_the_window_end_is_flushed() {
        let scan = scan("the and to of is", &DEFAULT);
        assert_eq!(scan.totals.words, 5);
        assert_eq!(scan.totals.run_counts.get(&5), Some(&1));
        assert_eq!(scan.totals.longest_run_words, 5);
        assert_eq!(scan.totals.longest_run, "the and to of is");
        assert_eq!(findings(&scan, FindingKind::Run).len(), 1);
    }

    #[test]
    fn run_ending_without_trailing_space_is_flushed() {
        let scan = scan("zz as se", &DEFAULT);
        assert_eq!(scan.totals.run_counts.get(&2), Some(&1));
        assert!(findings(&scan, FindingKind::Run).is_empty());
    }

    #[test]
    fn long_word_inside_a_run_is_listed_both_ways() {
        let scan = scan("zz murder as se i", &DEFAULT);
        let words = findings(&scan, FindingKind::Word);
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].text, "murder");
        assert_eq!(words[0].offset, 3);
        let runs = findings(&scan, FindingKind::Run);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "murder as se i");
    }

    #[test]
    fn short_words_and_short_runs_are_totalled_but_not_reported() {
        let scan = scan("as se", &DEFAULT);
        assert_eq!(scan.totals.run_counts.get(&2), Some(&1));
        assert!(scan.findings.is_empty());
    }

    #[test]
    fn thresholds_are_adjustable() {
        let loose = Thresholds {
            min_run_words: 2,
            min_word_length: 2,
        };
        let scan = scan("as se", &loose);
        assert_eq!(findings(&scan, FindingKind::Run).len(), 1);
        assert_eq!(findings(&scan, FindingKind::Word).len(), 2);
    }

    #[test]
    fn totals_merge_matches_a_single_scan() {
        let whole = scan("as se i zz the and to of", &DEFAULT);
        let mut merged = scan("as se i zz", &DEFAULT).totals;
        merged.merge(scan(" the and to of", &DEFAULT).totals);
        assert_eq!(merged.words, whole.totals.words);
        assert_eq!(merged.matches, whole.totals.matches);
        assert_eq!(merged.longest_run_words, whole.totals.longest_run_words);
    }

    fn naive_run_counts(text: &str) -> BTreeMap<usize, u64> {
        let mut counts = BTreeMap::new();
        let mut run = 0usize;
        for word in text.split(' ').filter(|word| !word.is_empty()) {
            if dictionary().contains(word) {
                run += 1;
            } else {
                if run >= 2 {
                    *counts.entry(run).or_default() += 1;
                }
                run = 0;
            }
        }
        if run >= 2 {
            *counts.entry(run).or_default() += 1;
        }
        counts
    }

    #[test]
    fn run_counts_match_a_naive_reference_scan() {
        for seed in 0u64..4 {
            let text = crate::window::window_text(seed, 200_000);
            let scan = scan_window(text.bytes(), &DEFAULT);
            assert_eq!(
                scan.totals.run_counts,
                naive_run_counts(&text),
                "run counts differ for seed {seed}"
            );
        }
    }

    #[test]
    fn merge_is_associative_and_order_independent() {
        let a = scan("as se i zz", &DEFAULT).totals;
        let b = scan("the and to of is", &DEFAULT).totals;
        let c = scan("yy murder king", &DEFAULT).totals;
        let mut left = a.clone();
        left.merge(b.clone());
        left.merge(c.clone());
        let mut right = c;
        right.merge(b);
        right.merge(a);
        assert_eq!(left, right);
        assert_eq!(left.run_counts.get(&3), Some(&1));
        assert_eq!(left.run_counts.get(&5), Some(&1));
    }
}

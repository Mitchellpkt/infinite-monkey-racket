//! Regenerates the window a finding came from and confirms the finding sits
//! at the offset its CSV row records.
//!
//! Verification needs only the seed and length a row carries, so it works on
//! any machine and at any time after the run that produced the row: the same
//! window text is rebuilt from the seed alone.

use crate::run::Row;
use crate::window::window_text;
use std::path::{Path, PathBuf};

/// Characters of window text shown on each side of a finding.
pub const CONTEXT_CHARS: usize = 40;

/// A confirmed finding and the file holding the window it was found in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    pub window_path: PathBuf,
    pub context: String,
}

/// File a window of `seed` is saved under.
pub fn window_file_name(seed: u64) -> String {
    format!("window-seed{seed}.txt")
}

/// Rebuilds `row`'s window into `out_dir` and checks that the recorded
/// finding starts at the recorded offset.
///
/// The window is saved before the check, so a mismatch still leaves the text
/// available for review.
pub fn verify_row(row: &Row, out_dir: &Path) -> Result<Verified, String> {
    let window_chars = to_usize(row.window_chars, "window_chars")?;
    let offset = to_usize(row.offset, "offset")?;
    let end = offset
        .checked_add(row.text.len())
        .ok_or_else(|| format!("finding at offset {offset} overruns its window"))?;
    if end > window_chars {
        return Err(format!(
            "the {} characters at offset {offset} end at {end}, past the {window_chars}-character window",
            row.text.len()
        ));
    }

    let text = window_text(row.seed, window_chars);
    let window_path = save_window(row.seed, &text, out_dir)?;
    let found = &text[offset..end];
    if found != row.text {
        return Err(format!(
            "window seed {} holds `{found}` at offset {offset}, but the row records `{}`; \
             window saved to {}",
            row.seed,
            row.text,
            window_path.display()
        ));
    }
    Ok(Verified {
        window_path,
        context: context(&text, offset, row.text.len()),
    })
}

/// Rebuilds a window straight from its seed and length, for inspecting a
/// window that no CSV row points at.
pub fn save_window_by_seed(
    seed: u64,
    window_chars: u64,
    out_dir: &Path,
) -> Result<PathBuf, String> {
    let text = window_text(seed, to_usize(window_chars, "window_chars")?);
    save_window(seed, &text, out_dir)
}

/// Writes the window text verbatim, with no trailing newline, so the file is
/// exactly as long as the window.
fn save_window(seed: u64, text: &str, out_dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|err| format!("cannot create {}: {err}", out_dir.display()))?;
    let path = out_dir.join(window_file_name(seed));
    std::fs::write(&path, text).map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    Ok(path)
}

fn to_usize(value: u64, field: &str) -> Result<usize, String> {
    usize::try_from(value).map_err(|_| format!("{field} {value} does not fit this machine"))
}

/// The finding with up to `CONTEXT_CHARS` characters on each side, marked by
/// `>>` and `<<`; a clipped side ends in `...`.
pub fn context(text: &str, offset: usize, len: usize) -> String {
    let start = offset.saturating_sub(CONTEXT_CHARS);
    let end = (offset + len + CONTEXT_CHARS).min(text.len());
    let mut out = String::with_capacity(end - start + 16);
    if start > 0 {
        out.push_str("...");
    }
    out.push_str(&text[start..offset]);
    out.push_str(">>");
    out.push_str(&text[offset..offset + len]);
    out.push_str("<<");
    out.push_str(&text[offset + len..end]);
    if end < text.len() {
        out.push_str("...");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::Settings;
    use crate::scanner::FindingKind;

    fn row(seed: u64, window_chars: u64, text: &str, offset: u64) -> Row {
        Row {
            char_length: text.len(),
            word_count: 1,
            kind: FindingKind::Word,
            text: text.to_string(),
            seed,
            window_index: 0,
            window_chars,
            offset,
            global_offset: offset,
        }
    }

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "hamlet-monkey-verify-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    #[test]
    fn a_finding_from_the_scanner_verifies() {
        use crate::scanner;
        let settings = Settings {
            total_chars: 3_000_000,
            window_size: 250_000,
            starting_seed: 0,
            min_run_words: 2,
            min_word_length: 2,
        };
        let thresholds = settings.thresholds();
        let (seed, len) = settings.window(3);
        let scan = scanner::scan_window(window_text(seed, len as usize).bytes(), &thresholds);
        let finding = scan.findings.first().expect("window has findings");
        let row = row(seed, len, &finding.text, finding.offset as u64);
        let dir = scratch_dir("scanned");
        let verified = verify_row(&row, &dir).expect("row verifies");
        assert_eq!(
            verified.window_path,
            dir.join(format!("window-seed{seed}.txt"))
        );
        assert!(verified.context.contains(&format!(">>{}<<", finding.text)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_changed_text_is_rejected() {
        let dir = scratch_dir("mismatch");
        let mut bad = row(0, 1_000, "as se i", 10);
        bad.text.push('x');
        let err = verify_row(&bad, &dir).expect_err("mismatch fails");
        assert!(err.contains("records"), "unexpected error: {err}");
        assert!(
            dir.join("window-seed0.txt").exists(),
            "the window is saved for review even when the check fails"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_finding_past_the_window_end_is_rejected() {
        let dir = scratch_dir("overrun");
        let row = row(0, 100, "as se i", 96);
        let err = verify_row(&row, &dir).expect_err("overrun fails");
        assert!(err.contains("past the 100-character window"), "{err}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn saved_window_text_matches_the_generator() {
        let dir = scratch_dir("saved");
        let path = save_window_by_seed(42, 5_000, &dir).expect("window saves");
        assert_eq!(path, dir.join("window-seed42.txt"));
        let text = std::fs::read_to_string(&path).expect("read window");
        assert_eq!(text, window_text(42, 5_000));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn context_marks_the_finding_and_clips_long_sides() {
        assert_eq!(context("zz as se i yy", 3, 7), "zz >>as se i<< yy");
        let text = "a".repeat(200);
        let wide = context(&text, 50, 7);
        assert_eq!(wide.matches(">>").count(), 1);
        assert_eq!(wide.matches("<<").count(), 1);
        assert_eq!(
            wide.len(),
            3 + CONTEXT_CHARS + 2 + 7 + 2 + CONTEXT_CHARS + 3
        );
        assert!(wide.starts_with("...aaa") && wide.ends_with("aaa..."));
        let at_start = context(&text, 1, 3);
        assert!(at_start.starts_with("a>>aaa<<"));
        assert!(!at_start.starts_with("..."));
        assert!(at_start.ends_with("..."));
    }
}

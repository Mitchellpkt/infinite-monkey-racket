//! Regenerates the window behind a findings CSV row and confirms the finding
//! at its recorded offset, or saves a window straight from its seed.

use clap::Parser;
use hamlet_monkey::run::Row;
use hamlet_monkey::scanner::FindingKind;
use hamlet_monkey::verify;
use std::path::{Path, PathBuf};

/// Rebuilds one window from its seed, saves its text, and checks a finding.
///
/// Give either --findings with --row to verify a CSV row, or --seed with
/// --window-chars to save a window that no row points at.
#[derive(Debug, Parser)]
#[command(name = "verify", version, about)]
struct Cli {
    /// Findings CSV written by generate_and_search.
    #[arg(long, required_unless_present_any = ["seed", "window_chars"])]
    findings: Option<PathBuf>,

    /// 1-based data row of the CSV to verify (the header is not a row).
    #[arg(long, requires = "findings")]
    row: Option<usize>,

    /// Seed of the window to save.
    #[arg(long, requires = "window_chars", conflicts_with = "findings")]
    seed: Option<u64>,

    /// Characters in the window to save.
    #[arg(long, requires = "seed")]
    window_chars: Option<u64>,

    /// Directory the window text is written to.
    #[arg(long, default_value = ".")]
    out_dir: PathBuf,
}

fn parse_csv_row(path: &Path, number: usize) -> Result<Row, Box<dyn std::error::Error>> {
    if number == 0 {
        return Err("--row is 1-based; the first data row is 1".into());
    }
    let mut reader = csv::Reader::from_path(path)?;
    for (index, row) in reader.deserialize::<Row>().enumerate() {
        if index + 1 == number {
            return Ok(row?);
        }
    }
    Err(format!("{} has no data row {number}", path.display()).into())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    if let (Some(findings), Some(number)) = (&cli.findings, cli.row) {
        let row = parse_csv_row(findings, number)?;
        let verified = verify::verify_row(&row, &cli.out_dir)?;
        println!(
            "Row {number}: {} `{}` ({} characters, {} words)",
            kind_label(row.kind),
            row.text,
            row.char_length,
            row.word_count
        );
        println!(
            "Window: seed {} of {} characters, index {}, global offset {}",
            row.seed, row.window_chars, row.window_index, row.global_offset
        );
        println!("Saved: {}", verified.window_path.display());
        println!("Context: {}", verified.context);
        return Ok(());
    }

    let (seed, window_chars) = match (cli.seed, cli.window_chars) {
        (Some(seed), Some(window_chars)) => (seed, window_chars),
        _ if cli.findings.is_some() => return Err("--row is required with --findings".into()),
        _ => {
            return Err("give either --findings with --row, or --seed with --window-chars".into());
        }
    };
    let path = verify::save_window_by_seed(seed, window_chars, &cli.out_dir)?;
    println!("Saved: {} ({window_chars} characters)", path.display());
    Ok(())
}

fn kind_label(kind: FindingKind) -> &'static str {
    match kind {
        FindingKind::Run => "run",
        FindingKind::Word => "word",
    }
}

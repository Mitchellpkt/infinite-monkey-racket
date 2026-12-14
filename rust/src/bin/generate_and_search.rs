//! Generates seeded windows in parallel, searches them, and writes the
//! findings CSV plus its summary.

use clap::Parser;
use hamlet_monkey::run::{self, Settings};
use std::path::PathBuf;
use std::time::Instant;

/// Splits the generated text into seeded windows, searches them in parallel,
/// and writes a sorted findings CSV plus a totals summary.
#[derive(Debug, Parser)]
#[command(name = "generate_and_search", version, about)]
struct Cli {
    /// Total number of characters to generate.
    #[arg(long, default_value = "10_000_000", value_parser = parse_u64)]
    total_chars: u64,

    /// Characters per window; window i uses seed starting_seed + i.
    #[arg(long, default_value = "1_000_000", value_parser = parse_u64)]
    window_size: u64,

    /// Worker threads scanning windows.
    #[arg(long, default_value_t = 16, value_parser = parse_usize)]
    num_workers: usize,

    /// Seed of window 0; each following window increments it by one.
    #[arg(long, default_value = "0", value_parser = parse_u64)]
    starting_seed: u64,

    /// Report runs of at least this many consecutive dictionary words.
    #[arg(long, default_value_t = 3, value_parser = parse_usize)]
    min_run_words: usize,

    /// Report matched words of at least this many letters.
    #[arg(long, default_value_t = 6, value_parser = parse_usize)]
    min_word_length: usize,

    /// Findings CSV path; the summary is written beside it as <out>.summary.json.
    #[arg(long, default_value = "findings.csv")]
    out: PathBuf,
}

fn parse_u64(raw: &str) -> Result<u64, String> {
    let digits: String = raw.chars().filter(|c| *c != '_').collect();
    digits
        .parse()
        .map_err(|_| format!("`{raw}` is not a non-negative integer"))
}

fn parse_usize(raw: &str) -> Result<usize, String> {
    let digits: String = raw.chars().filter(|c| *c != '_').collect();
    digits
        .parse()
        .map_err(|_| format!("`{raw}` is not a non-negative integer"))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let settings = Settings {
        total_chars: cli.total_chars,
        window_size: cli.window_size,
        starting_seed: cli.starting_seed,
        min_run_words: cli.min_run_words,
        min_word_length: cli.min_word_length,
    };

    let started = Instant::now();
    let output = run::generate_and_search(settings, cli.num_workers, &cli.out)?;
    let elapsed = started.elapsed();

    print!("{}", output.summary.report());
    println!();
    println!(
        "Windows: {} of {} characters",
        output.summary.window_count, settings.window_size
    );
    println!(
        "Findings written: {} to {}",
        output.summary.finding_count,
        cli.out.display()
    );
    println!("Summary written: {}", run::summary_path(&cli.out).display());
    println!("Elapsed: {:.3} s", elapsed.as_secs_f64());
    let chars_per_second = settings.total_chars as f64 / elapsed.as_secs_f64();
    println!("Throughput: {:.0} chars/s", chars_per_second);
    Ok(())
}

# Reproducible Rust version

This crate is a cross-platform Rust implementation of the experiment, built for runs far larger than one machine can hold in memory. It splits the character count into independent windows, scans them in parallel, and keeps only a small findings file; no generated text is stored.

## Build

From this folder:

```bash
cargo build --release
```

The Hamlet dictionary is compiled into the programs, so the binaries run from any directory.

## Seeded windows

Window `i` uses seed `starting_seed + i` and is exactly `--window-size` characters long (the last window may be shorter). Its characters come from a hand-written xoshiro256++ generator seeded through SplitMix64, using integer arithmetic only, so a seed produces the same text on every platform and after any dependency upgrade. Words and runs never cross a window boundary; each window is its own text.

`rand` is deliberately not used, because its output is not promised to stay the same across versions. Golden tests in `tests/golden.rs` pin the exact text of seeds 0 and 42.

## Generate and search

```bash
cargo run --release --bin generate_and_search -- \
  --total-chars 10000000000 \
  --window-size 1000000 \
  --num-workers 16 \
  --starting-seed 0
```

| Flag | Default | Meaning |
|---|---|---|
| `--total-chars` | `10_000_000` | Characters to generate in total |
| `--window-size` | `1_000_000` | Characters per window |
| `--num-workers` | `16` | Worker threads scanning windows |
| `--starting-seed` | `0` | Seed of window 0; window `i` uses `starting_seed + i` |
| `--min-run-words` | `3` | Report runs of at least this many dictionary words |
| `--min-word-length` | `6` | Report matched words of at least this many letters |
| `--out` | `findings.csv` | Findings file; the summary is written beside it |

Windows queue up and free workers pull from the queue, so the result does not depend on `--num-workers`: one worker and sixteen write byte-identical files. The worker count is not recorded in the summary for that reason.

Findings are runs of at least `--min-run-words` consecutive dictionary words and matched words of at least `--min-word-length` letters. A long word inside a qualifying run is listed twice, once as a `word` row and once inside the `run` row.

## Findings CSV

Rows are sorted by character length descending, so the longest findings come first; ties break by word count, then seed, then offset, which makes the file identical whatever the worker count. Fields are quoted and escaped by the CSV writer as needed.

| Column | Meaning |
|---|---|
| `char_length` | Length of the finding's text in characters, spaces included |
| `word_count` | Words in the finding |
| `kind` | `run` or `word` |
| `text` | The exact characters at `offset` in the window, including every space between a run's words (a run can contain `war  i` with two); this is what `verify` compares against |
| `seed` | Seed of the window it was found in |
| `window_index` | Index of that window in the run |
| `window_chars` | Length of that window (the last one may be shorter) |
| `offset` | 0-based character offset of the finding inside its window |
| `global_offset` | Offset from the start of the whole generated text |

At the default thresholds, a run much smaller than about 150 million characters typically finds no 3-word runs and writes a CSV with only the header row. That is expected. Lower the thresholds to see findings on a small run:

```bash
cargo run --release --bin generate_and_search -- \
  --total-chars 10000000 --min-run-words 2 --min-word-length 2
```

Totals that do not fit as rows — total words, per-word match counts, matches by length, run counts and the longest run — go in `<out>.summary.json` and are also printed as the Racket report.

## Verify a finding

`verify` rebuilds the window behind a CSV row, saves its text as `window-seed<S>.txt`, and checks that the finding sits at the recorded offset. The window is saved before the check, so a mismatch still leaves the text available for review.

```bash
# Verify the first data row of the CSV (rows are 1-based; the header is not a row)
cargo run --release --bin verify -- --findings findings.csv --row 1 --out-dir windows/

# Save a window directly from its seed, without a CSV
cargo run --release --bin verify -- --seed 42 --window-chars 1000000 --out-dir windows/
```

It prints the finding, its window position and a context line with the finding marked `>>like this<<`, and exits nonzero if the text at the recorded offset differs from the row.

## A measured run

One billion characters in 1,000 windows of one million, scanned by 16 workers:

| Measurement | Result |
|---|---:|
| Characters | 1,000,000,000 |
| Windows | 1,000 |
| Workers | 16 |
| Elapsed | 0.43–0.48 s |
| Throughput | about 2.1 billion characters per second |
| Findings at default thresholds | 10 |

Extrapolated at that rate, 1 trillion characters take about 8 minutes on the same machine. The rate is linear in the character count; the finding count and the memory held stay small because only findings are kept.

## Tests

From this folder:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

The tests cover the pinned text for seeds 0 and 42, the scanner, identical output for one and four workers, and verifying every row of a small run.

`../.github/workflows/rust-cross-platform.yml` runs these tests on Linux and Windows once the code is pushed, and fails unless both platforms produce byte-identical output, which turns cross-platform reproducibility into an observed result on those platforms. macOS is not currently in CI.

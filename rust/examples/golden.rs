//! Recomputes the golden literals in `tests/golden.rs` with `cargo run --release --example golden`.

use hamlet_monkey::window::window_text;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn main() {
    for seed in [0u64, 42] {
        let text = window_text(seed, 1_000_000);
        println!("seed {seed}: 0x{:016x}", fnv1a(text.as_bytes()));
    }
    println!("first 200 of seed 0: {:?}", window_text(0, 200));
}

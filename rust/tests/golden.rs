//! Pins the exact characters each seed produces.
//!
//! These literals are the reproducibility contract: a change to the generator,
//! its seeding or the symbol decoding must make one of these tests fail, since
//! old findings CSVs would no longer be verifiable.

use hamlet_monkey::window::window_text;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[test]
fn fingerprint_of_first_million_chars_seed_0() {
    let text = window_text(0, 1_000_000);
    assert_eq!(fnv1a(text.as_bytes()), 0x3cb3_2b1e_8de8_1a78);
}

#[test]
fn fingerprint_of_first_million_chars_seed_42() {
    let text = window_text(42, 1_000_000);
    assert_eq!(fnv1a(text.as_bytes()), 0x4f3c_4140_760b_6309);
}

#[test]
fn first_200_chars_of_seed_0() {
    const EXPECTED: &str = "rnkkqmxnunnsyjzukjejnmzhquc cgitfvgpafxzjnlkerxdzvtmdhwyzphapvvduuonfwwvzbdbpeg aimqkpahvpcjmqtbpyoatjtypbzkjfxfffpgoleohvpbixbcaiawehyaoqjdfeqlnvbvlrnbjflrpnygffuxfdyxnfapwppcnqvavqlsqphfybpxyzvtqild";
    assert_eq!(window_text(0, 200), EXPECTED);
}

#[test]
fn a_window_is_a_prefix_of_a_longer_window_with_the_same_seed() {
    let long = window_text(7, 5_000);
    assert_eq!(&long[..1_000], window_text(7, 1_000));
}

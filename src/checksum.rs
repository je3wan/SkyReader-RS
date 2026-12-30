//! CRC-16/CCITT-FALSE over logical data, excluding sector trailers.
use crate::{
    catalog::Kind,
    figure::{AREAS, Dump, put, word},
};

fn crc(parts: &[&[u8]]) -> u16 {
    let mut value = 0xffff;
    for &byte in parts.iter().flat_map(|part| part.iter()) {
        value ^= u16::from(byte) << 8;
        for _ in 0..8 {
            value = if value & 0x8000 != 0 {
                (value << 1) ^ 0x1021
            } else {
                value << 1
            };
        }
    }
    value
}

pub(crate) fn header(b: &Dump) -> bool {
    crc(&[&b[..30]]) == word(b, 30) && b[..4].iter().fold(0, |x, y| x ^ y) == b[4]
}

fn values(b: &Dump, a: usize, kind: Kind) -> [u16; 4] {
    let mut data = [0; 0x150];
    for (i, chunk) in data.chunks_exact_mut(16).enumerate() {
        let start = a + 16 * (i + i / 3);
        chunk.copy_from_slice(&b[start..start + 16]);
    }
    let one = crc(&[&data[..14], &[5, 0]]);
    let two = crc(&[&data[16..64]]);
    let three = match kind {
        Kind::Trap => crc(&[&data[64..]]),
        Kind::Crystal => crc(&[&data[64..320]]),
        _ => crc(&[&data[64..112], &[0; 224]]),
    };
    let four = crc(&[&[6, 1], &data[114..176]]);
    [one, two, three, four]
}

pub(crate) fn checks(b: &Dump, a: usize, kind: Kind) -> Vec<bool> {
    let offsets = [14, 12, 10, 144];
    let count = if matches!(kind, Kind::Trap | Kind::Crystal) {
        3
    } else {
        4
    };
    offsets
        .into_iter()
        .zip(values(b, a, kind))
        .take(count)
        .map(|(i, v)| word(b, a + i) == v)
        .collect()
}

pub(crate) fn seal_header(b: &mut Dump) {
    b[4] = b[..4].iter().fold(0, |x, y| x ^ y);
    put(b, 30, crc(&[&b[..30]]));
}

pub(crate) fn seal(b: &mut Dump, kind: Kind) {
    seal_header(b);
    for a in AREAS {
        let [_, two, three, four] = values(b, a, kind);
        if !matches!(kind, Kind::Trap | Kind::Crystal) {
            put(b, a + 144, four);
        }
        put(b, a + 10, three);
        put(b, a + 12, two);
        // Type 1 covers both freshly stored checksums.
        put(b, a + 14, crc(&[&b[a..a + 14], &[5, 0]]));
    }
}

#[test]
fn standard_check_value() {
    assert_eq!(crc(&[b"123456789"]), 0x29b1);
}

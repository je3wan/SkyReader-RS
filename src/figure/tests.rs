use super::*;
use Field::*;

fn sample(id: u16, variant: u16) -> Figure {
    let mut b = [0; 1024];
    b[..5].copy_from_slice(&[1, 2, 3, 4, 4]);
    put(&mut b, 16, id);
    put(&mut b, 28, variant);
    b[0x89] = 1;
    b[0x249] = 2;
    b[0x83] = 95;
    b[0x243] = 42;
    for block in (3..64).step_by(4) {
        b[16 * block..16 * block + 16].fill(0x5c);
    }
    seal(&mut b, Kind::of(id));
    Figure::open(&b).unwrap()
}

#[test]
fn no_op_and_unknown_id_are_lossless() {
    for id in [16, 65535] {
        let f = sample(id, 0);
        assert_eq!(f.apply(&[], false).unwrap().bytes, f.bytes);
        let wire = f.encode(Encoding::Encrypted).unwrap();
        let other = Figure::open(&wire).unwrap();
        assert_eq!(other.bytes, f.bytes);
        assert_eq!(other.encoding, Encoding::Encrypted);
        assert_eq!(other.encode(Encoding::Encrypted).unwrap(), wire);
    }
    assert!(sample(65535, 0).apply(&[(Gold, "5")], false).is_err());
}

#[test]
fn invalid_inputs() {
    for n in [0, 1, 1023, 1024, 1025, 2048, 4096] {
        assert!(Figure::open(&vec![0; n]).is_err());
    }
    assert!(Figure::open(&[0x44; 1024]).is_err());
}

#[test]
fn active_copy_and_changed_ranges() {
    let f = sample(16, 0);
    assert_eq!(f.value(Gold), "42");
    let g = f.apply(&[(Gold, "65000")], false).unwrap();
    for a in AREAS {
        assert_eq!(word(&g.bytes, a + 3), 65000);
    }
    assert!(g.valid());
    for i in 0usize..1024 {
        if !AREAS
            .iter()
            .any(|a| matches!(i.checked_sub(*a), Some(3 | 4 | 9 | 14 | 15 | 144..=146)))
        {
            assert_eq!(g.bytes[i], f.bytes[i], "unknown byte {i:#x}");
        }
    }
    assert!(f.apply(&[(Gold, "65001")], false).is_err());
    assert_eq!(f.value(Gold), "42");
}

#[test]
fn split_utf16_without_touching_trailers() {
    let f = sample(16, 0);
    let name = "Kérä夜12🌟abcd";
    let g = f.apply(&[(Nickname, name)], false).unwrap();
    assert_eq!(g.value(Nickname), name);
    for a in AREAS {
        assert_eq!(g.bytes[a + 48..a + 64], f.bytes[a + 48..a + 64]);
    }
    assert_eq!(Figure::open(&g.bytes).unwrap().encoding, Encoding::Plain);
    assert!(f.apply(&[(Nickname, "12345678901234🌟")], false).is_err());
}

#[test]
fn levels_and_downgrade() {
    let mut f = sample(16, 0);
    for (i, &xp) in LEVELS.iter().enumerate().rev() {
        f = f.apply(&[(Experience, &xp.to_string())], false).unwrap();
        assert_eq!(level(xp), i + 1);
        assert_eq!(f.value(Experience), xp.to_string());
        assert!(f.valid());
    }
}

#[test]
fn protected_identity_and_special_layouts() {
    assert!(
        sample(621, 20480)
            .apply(&[(Identity, "16/0")], false)
            .is_err()
    );
    assert!(
        sample(16, 0)
            .apply(&[(Identity, "621/20480")], false)
            .is_err()
    );
    let car = sample(3220, 16384)
        .apply(&[(Gearbits, "100"), (Accessory(1), "5")], false)
        .unwrap();
    assert_eq!(car.bytes[0x2d8], 100);
    assert_eq!(car.bytes[0x99], 5);
    assert!(car.valid());
    let trap = sample(210, 12290)
        .apply(&[(Villain(2, 0), "4"), (VillainName(2), "茶")], false)
        .unwrap();
    assert_eq!(trap.bytes[0x110], 4);
    assert_eq!(trap.value(VillainName(2)), "茶");
    assert!(trap.valid());
}

#[test]
fn encrypted_block_matches_independent_fixture() {
    // Generated independently using binascii.crc_hqx and openssl enc.
    let f = sample(16, 0);
    assert_eq!(&f.bytes[30..32], &[0xa2, 0xbd]);
    assert_eq!(&f.bytes[138..144], &[0x46, 0xe0, 0x9d, 0xdf, 0xe9, 0xca]);
    let wire = f.encode(Encoding::Encrypted).unwrap();
    assert_eq!(
        &wire[128..144],
        &[
            154, 8, 126, 123, 131, 105, 120, 220, 9, 178, 248, 79, 123, 184, 53, 185
        ]
    );
    for i in 0..64 {
        if i < 8 || i % 4 == 3 {
            assert_eq!(wire[16 * i..16 * i + 16], f.bytes[16 * i..16 * i + 16]);
        }
    }
}

#[test]
fn preserve_active_area_after_checksum_repair() {
    let mut f = sample(16, 0);
    f.bytes[0x24e] ^= 1;
    assert_eq!(f.active(), 0);
    let g = f.apply(&[], true).unwrap();
    assert!(g.valid());
    assert_eq!(g.value(Gold), "95");
}

#[test]
fn wraps_and_ties() {
    let mut f = sample(16, 0);
    for (a, b, active) in [
        (7, 7, 0),
        (255, 0, 1),
        (255, 254, 0),
        (0, 255, 0),
        (254, 255, 1),
    ] {
        f.bytes[0x89] = a;
        f.bytes[0x249] = b;
        seal(&mut f.bytes, Kind::Character);
        assert_eq!(f.active(), active);
        let g = f.apply(&[(Hero, "4")], false).unwrap();
        assert_eq!(g.active(), active);
    }
}

#[test]
fn all_fields_survive_reload() {
    let mut f = sample(16, 0);
    f.bytes[20] = 29;
    assert_eq!(f.web_code(), "22222-22232");
    let edits = [
        (Identity, "4/0"),
        (Hero, "97"),
        (Challenges, "4294967295"),
        (Hat, "279"),
        (Path, "2"),
        (System, "7"),
        (Experience, "197500"),
    ];
    let g = f.apply(&edits, false).unwrap();
    let h = Figure::open(&g.encode(Encoding::Encrypted).unwrap()).unwrap();
    for (field, v) in edits {
        assert_eq!(h.value(field), v);
    }
    for a in AREAS {
        assert_eq!(word(&h.bytes, a + 16), 0x03ff);
        assert_eq!(h.bytes[a + 0x9e], 23);
        assert_eq!(h.bytes[a + 0x17], 2);
    }
    assert!(h.valid());
}

#[test]
fn fresh_figure_with_header_can_be_backed_up() {
    let mut f = sample(16, 0);
    f.bytes[128..].fill(0);
    let fresh = Figure::open(&f.bytes).unwrap();
    assert!(!fresh.editable());
    assert_eq!(fresh.encode(Encoding::Plain).unwrap(), f.bytes);
}

#[test]
fn serial_change_is_confined_to_an_eligible_backup() {
    let f = sample(16, 0);
    let mut g = f.clone();
    g.set_serial([5, 6, 7, 8]).unwrap();
    assert_eq!(g.serial(), "05060708");
    assert_eq!(g.bytes[4], 12);
    assert!(g.valid());
    assert_eq!(&f.bytes[32..], &g.bytes[32..]);
    assert!(sample(621, 20480).set_serial([1; 4]).is_err());
}

#[test]
fn last_villain_does_not_change_trailers_or_neighbors() {
    let f = sample(210, 12290);
    let g = f
        .apply(
            &[
                (Count, "6"),
                (Villain(5, 0), "42"),
                (Villain(5, 1), "1"),
                (VillainName(5), "123456🌙abcdefg"),
            ],
            false,
        )
        .unwrap();
    assert_eq!(g.value(VillainName(5)), "123456🌙abcdefg");
    assert_eq!(g.value(Villain(5, 0)), "42");
    assert_eq!(g.value(Villain(4, 0)), "0");
    assert!(g.valid());
    for block in (3..64).step_by(4) {
        assert_eq!(
            g.bytes[16 * block..16 * block + 16],
            f.bytes[16 * block..16 * block + 16]
        );
    }
}

#[test]
fn reject_invalid_fields_and_ranges() {
    let f = sample(16, 0);
    for edit in [
        (Hero, "101"),
        (Experience, "197501"),
        (Challenges, "4294967296"),
        (Gold, "-1"),
        (Hat, "511"),
        (Gearbits, "50"),
        (Path, "1"),
    ] {
        assert!(f.apply(&[edit], false).is_err(), "{edit:?}");
    }
}

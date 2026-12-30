use crate::{
    catalog::{self, Identity as Id, Kind},
    checksum::{self, seal},
    codec,
};
use std::fmt;

#[cfg(test)]
mod tests;

pub(crate) type Dump = [u8; 1024];
pub(crate) const AREAS: [usize; 2] = [0x80, 0x240];
pub(crate) const LEVELS: [u32; 20] = [
    0, 1000, 2200, 3800, 6000, 9000, 13000, 18200, 24800, 33000, 42700, 53900, 66600, 80800, 96500,
    113700, 132400, 152600, 174300, 197500,
];

pub(crate) fn level(xp: u32) -> usize {
    LEVELS.partition_point(|&min| min <= xp)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    Plain,
    Encrypted,
}
impl Encoding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Plain => "Decrypted",
            Self::Encrypted => "Encrypted",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Size(usize),
    Unrecognized,
    Codec,
    Invalid(&'static str),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size(2048) => write!(
                f,
                "2 KB Maxlander pairs are unsupported. Open a single 1 KB figure."
            ),
            Self::Size(n) => write!(f, "Expected 1,024 bytes. This file contains {n} bytes."),
            Self::Unrecognized => write!(
                f,
                "Unrecognized or damaged figure. No valid save area was found."
            ),
            Self::Codec => write!(f, "OpenSSL could not convert the figure data."),
            Self::Invalid(reason) => f.write_str(reason),
        }
    }
}
impl std::error::Error for Error {}

pub(crate) fn word(b: &Dump, i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
pub(crate) fn put(b: &mut Dump, i: usize, n: u16) {
    b[i..i + 2].copy_from_slice(&n.to_le_bytes());
}

#[derive(Clone, Debug)]
pub(crate) struct Figure {
    bytes: Dump,
    pub encoding: Encoding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Nickname,
    Gold,
    Experience,
    Hero,
    Challenges,
    Hat,
    Path,
    System,
    Identity,
    Gearbits,
    Accessory(usize),
    Count,
    Variant,
    Villain(usize, usize),
    VillainName(usize),
}
use Field::*;

const INVALID: Error = Error::Invalid("This field is unavailable for this figure.");
const HAT_OFFSETS: [usize; 4] = [0x14, 0x95, 0x9c, 0x9e];

fn name_indices(start: usize) -> impl Iterator<Item = usize> {
    (start..).step_by(2).filter(|i| i / 16 % 4 != 3).take(15)
}
fn name(b: &Dump, start: usize) -> String {
    let units: Vec<_> = name_indices(start)
        .map(|i| word(b, i))
        .take_while(|&n| n != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn empty_payload(b: &Dump) -> bool {
    b.chunks_exact(16)
        .enumerate()
        .skip(8)
        .all(|(i, block)| i % 4 == 3 || block == [0; 16])
}

fn newer(x: u8, y: u8) -> usize {
    match (x, y) {
        (255, 0) => 1,
        (0, 255) => 0,
        _ => usize::from(y > x),
    }
}

impl Figure {
    pub fn open(input: &[u8]) -> Result<Self, Error> {
        let raw: Dump = input.try_into().map_err(|_| Error::Size(input.len()))?;
        if raw.iter().all(|&b| b == raw[0]) {
            return Err(Error::Unrecognized);
        }
        // Use the format's checksums, never the character set of the nickname.
        let kind = Kind::of(word(&raw, 16));
        let recognized = |b: &Dump| {
            (checksum::header(b) && empty_payload(b))
                || AREAS.iter().any(|&a| {
                    let ok = checksum::checks(b, a, kind);
                    ok.iter().filter(|&&c| c).count() >= 2
                })
        };
        if recognized(&raw) {
            return Ok(Self {
                bytes: raw,
                encoding: Encoding::Plain,
            });
        }
        let bytes = codec::convert(raw, Encoding::Plain)?;
        if recognized(&bytes) {
            return Ok(Self {
                bytes,
                encoding: Encoding::Encrypted,
            });
        }
        Err(Error::Unrecognized)
    }

    pub fn encode(&self, encoding: Encoding) -> Result<Dump, Error> {
        match encoding {
            Encoding::Plain => Ok(self.bytes),
            Encoding::Encrypted => codec::convert(self.bytes, encoding),
        }
    }

    pub fn id(&self) -> Id {
        Id(word(&self.bytes, 16), word(&self.bytes, 28))
    }
    pub fn kind(&self) -> Kind {
        Kind::of(self.id().0)
    }
    pub fn editable(&self) -> bool {
        !empty_payload(&self.bytes)
            && self.id().name().is_some()
            && matches!(self.kind(), Kind::Character | Kind::Vehicle | Kind::Trap)
    }
    pub fn set_serial(&mut self, serial: [u8; 4]) -> Result<(), Error> {
        if !self.editable() || !self.id().changeable() {
            return Err(INVALID);
        }
        self.bytes[..4].copy_from_slice(&serial);
        checksum::seal_header(&mut self.bytes);
        Ok(())
    }

    pub fn serial(&self) -> String {
        self.bytes[..4].iter().map(|b| format!("{b:02X}")).collect()
    }
    pub fn web_code(&self) -> String {
        let mut n = 0u64;
        for &v in self.bytes[20..27].iter().rev() {
            n = n * 256 + u64::from(v);
        }
        if n == 0 {
            return "N/A".into();
        }
        let mut code = String::new();
        for digit in 0..10 {
            if digit == 5 {
                code.insert(0, '-');
            }
            code.insert(
                0,
                b"23456789BCDFGHJKLMNPQRSTVWXYZ"[(n % 29) as usize] as char,
            );
            n /= 29;
        }
        code
    }
    pub fn header_valid(&self) -> bool {
        checksum::header(&self.bytes)
    }
    pub fn checks(&self, index: usize) -> Vec<bool> {
        checksum::checks(&self.bytes, AREAS[index], self.kind())
    }
    pub fn valid(&self) -> bool {
        self.header_valid() && (0..2).all(|i| self.checks(i).into_iter().all(|c| c))
    }
    pub fn counter(&self, index: usize) -> u8 {
        self.bytes[AREAS[index] + 9]
    }
    pub fn active(&self) -> usize {
        let valid = |i| self.checks(i).into_iter().take(3).all(|v| v);
        let (a, b) = (valid(0), valid(1));
        if a != b {
            return usize::from(b);
        }
        newer(self.counter(0), self.counter(1))
    }

    pub fn value(&self, field: Field) -> String {
        let b = &self.bytes;
        let a = AREAS[self.active()];
        let u16_at = |i: usize| word(b, a + i);
        let n = match field {
            Identity => return self.id().to_string(),
            Nickname => return name(b, a + 32),
            Gold => u16_at(3),
            Hero => u16_at(0x5a),
            Experience => {
                let xp = u32::from(u16_at(0))
                    + u32::from(u16_at(0x93))
                    + u32::from(u16_at(0x98))
                    + (u32::from(b[a + 0x9a]) << 16);
                return xp.to_string();
            }
            Challenges => {
                return (u32::from(u16_at(0x56)) + (u32::from(u16_at(0x58)) << 16)).to_string();
            }
            Hat => HAT_OFFSETS
                .iter()
                .rev()
                .find_map(|&i| {
                    let v = u16::from(b[a + i]);
                    (v != 0).then_some(if i == 0x9e { v + 256 } else { v })
                })
                .unwrap_or(0),
            Path => match b[a + 16] {
                0xfd => 1,
                0xff => 2,
                _ => 0,
            },
            System => match (b[a + 19], b[a + 23]) {
                (v @ 0..=4, _) => v.into(),
                (_, v @ 0..=3) => u16::from(v) + 5,
                _ => 9,
            },
            Gearbits => u16_at(0x98),
            Accessory(i) if i < 4 => b[a + 24 + i].into(),
            Count => b[a + 1].into(),
            Variant => u16::from(b[a] == 1 && b[a + 7] == b[a + 16]),
            Villain(i, j) if i < 6 && j < 4 => b[a + 16 + i * 64 + j].into(),
            VillainName(i) if i < 6 => return name(b, a + 20 + i * 64),
            _ => return String::new(),
        };
        n.to_string()
    }

    /// Build a candidate snapshot. Commit it only once the destination accepts it.
    pub fn apply(&self, edits: &[(Field, &str)], repair: bool) -> Result<Self, Error> {
        if edits.is_empty() && !repair {
            return Ok(self.clone());
        }
        if !self.editable() {
            return Err(INVALID);
        }
        let mut result = self.clone();
        let kind = self.kind();
        for &(field, value) in edits {
            if field == Identity {
                let (id, _) = catalog::FIGURES
                    .iter()
                    .find(|(id, _)| id.to_string() == value)
                    .ok_or(INVALID)?;
                if !self.id().changeable() || !id.changeable() {
                    return Err(INVALID);
                }
                put(&mut result.bytes, 16, id.0);
                put(&mut result.bytes, 28, id.1);
                continue;
            }
            for a in AREAS {
                write_field(&mut result.bytes, a, kind, field, value)?;
            }
        }
        for a in AREAS {
            let b = &mut result.bytes;
            if !edits.is_empty() {
                b[a + 9] = b[a + 9].wrapping_add(1);
                if kind != Kind::Trap {
                    b[a + 0x92] = b[a + 9];
                }
            }
            if kind == Kind::Trap
                && edits
                    .iter()
                    .any(|(f, _)| matches!(f, Variant | Villain(0, 0)))
            {
                b[a + 7] = if b[a] == 1 { b[a + 16] } else { 0 };
            }
        }
        // Sealing a previously invalid, newer copy must not silently switch
        // the document to its stale values. Keep the chosen copy in front.
        let current = self.active();
        let other = 1 - current;
        if newer(result.counter(0), result.counter(1)) != current {
            let latest = result.counter(current).max(1);
            for (index, value) in [(other, latest - 1), (current, latest)] {
                let a = AREAS[index];
                result.bytes[a + 9] = value;
                if kind != Kind::Trap {
                    result.bytes[a + 0x92] = value;
                }
            }
        }
        if edits
            .iter()
            .any(|&(field, value)| field == Path && value != "0")
            && word(&result.bytes, AREAS[current]) < 33000
        {
            return Err(Error::Invalid(
                "Reach level 10 before choosing a fairy path.",
            ));
        }
        seal(&mut result.bytes, kind);
        Ok(result)
    }
}

fn write_field(b: &mut Dump, a: usize, kind: Kind, field: Field, value: &str) -> Result<(), Error> {
    let number = |max: u32| {
        value
            .parse::<u32>()
            .ok()
            .filter(|&v| v <= max)
            .ok_or(Error::Invalid(match field {
                Experience => "Experience must be a whole number from 0 to 197500.",
                Hero => "Hero points must be a whole number from 0 to 100.",
                Gold => "Gold must be a whole number from 0 to 65000.",
                Challenges => "Heroic challenges must be a whole number from 0 to 4294967295.",
                Gearbits => "Gearbits must be a whole number from 0 to 33000.",
                Count => "Enter a villain count from 0 to 6.",
                _ => "Select an available option.",
            }))
    };
    let choice = |data: &'static str| {
        let id = number(255)? as u8;
        catalog::options(data)
            .any(|(n, _)| n == u16::from(id))
            .then_some(id)
            .ok_or(INVALID)
    };
    let set_name = |b: &mut Dump, start| {
        if value.encode_utf16().count() > 15 || value.contains('\0') {
            return Err(Error::Invalid(
                "Use at most 15 UTF-16 units for a nickname.",
            ));
        }
        for (i, u) in name_indices(start).zip(value.encode_utf16().chain(std::iter::repeat(0))) {
            put(b, i, u);
        }
        Ok(())
    };
    use Kind::*;
    match (kind, field) {
        (Character, Nickname) => set_name(b, a + 32)?,
        (Character, Gold) => put(b, a + 3, number(65000)? as u16),
        (Character, Hero) => put(b, a + 0x5a, number(100)? as u16),
        (Character, Challenges) => {
            b[a + 0x56..a + 0x5a].copy_from_slice(&number(u32::MAX)?.to_le_bytes())
        }
        (Character, Experience) => {
            let xp = number(197500)?;
            put(b, a, xp.min(33000) as u16);
            put(b, a + 0x93, xp.saturating_sub(33000).min(63500) as u16);
            b[a + 0x98..a + 0x9b].copy_from_slice(&xp.saturating_sub(96500).to_le_bytes()[..3]);
        }
        (Character, Hat) => {
            let id = number(511)? as u16;
            if !catalog::options(catalog::HATS).any(|(n, _)| n == id) {
                return Err(INVALID);
            }
            for i in HAT_OFFSETS {
                b[a + i] = 0
            }
            let i = match id {
                0..=45 => 0,
                46..=96 => 1,
                97..=255 => 2,
                _ => 3,
            };
            b[a + HAT_OFFSETS[i]] = id as u8;
        }
        (Character, Path) => put(b, a + 16, [0x0c00, 0x03fd, 0x03ff][number(2)? as usize]),
        (Character | Vehicle, System) => {
            let id = number(8)? as u8;
            (b[a + 19], b[a + 23]) = if id < 5 { (id, 4) } else { (5, id - 5) };
        }
        (Vehicle, Gearbits) => put(b, a + 0x98, number(33000)? as u16),
        (Vehicle, Accessory(i)) if i < 4 => b[a + 24 + i] = choice(catalog::ACCESSORIES[i])?,
        (Trap, Count) => b[a + 1] = number(6)? as u8,
        (Trap, Variant) => b[a] = number(1)? as u8,
        (Trap, Villain(i, j)) if i < 6 && j < 4 => {
            b[a + 16 + i * 64 + j] = match j {
                0 => choice(catalog::VILLAINS)?,
                1 => number(1)? as u8,
                2 => choice(catalog::HATS)?,
                _ => choice(catalog::TRINKETS)?,
            };
        }
        (Trap, VillainName(i)) if i < 6 => set_name(b, a + 20 + i * 64)?,
        _ => return Err(INVALID),
    }
    Ok(())
}

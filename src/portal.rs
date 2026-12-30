//! Non-Xbox Portal of Power via USB HID class control requests.
pub(crate) use crate::usb::{Device, detect};
use crate::{figure::Dump, usb::Usb};
use std::{
    io, thread,
    time::{Duration, Instant},
};

type Block = [u8; 16];

pub(crate) trait Portal {
    fn read(&mut self, block: u8) -> io::Result<Block>;
    fn write(&mut self, block: u8, data: Block) -> io::Result<()>;
}

fn changed() -> io::Error {
    io::Error::other("The figure or portal changed. Read the figure again.")
}

pub(crate) fn read(portal: &mut impl Portal) -> io::Result<Dump> {
    let mut data = [0; 1024];
    for (i, chunk) in data.chunks_exact_mut(16).enumerate() {
        chunk.copy_from_slice(&portal.read(i as u8)?);
    }
    if data[..16] != portal.read(0)? {
        return Err(changed());
    }
    Ok(data)
}

/// Only write changed payload blocks. Finish the older copy before the
/// active one, and commit its checksum block last.
pub(crate) fn write(portal: &mut impl Portal, target: &Dump, active: usize) -> io::Result<()> {
    let old = read(portal)?;
    if old[..32] != target[..32] {
        return Err(io::Error::other(
            "Figure identity does not match this backup.",
        ));
    }
    for area in [1 - active, active] {
        let start = 8 + 28 * area;
        for i in (start..start + 28).rev().filter(|i| i % 4 != 3) {
            let span = i * 16..i * 16 + 16;
            if old[span.clone()] == target[span.clone()] {
                continue;
            }
            if portal.read(0)? != old[..16] || portal.read(i as u8)? != old[span.clone()] {
                return Err(changed());
            }
            let block = target[span].try_into().expect("16-byte payload block");
            portal.write(i as u8, block)?;
            if portal.read(i as u8)? != block {
                return Err(io::Error::other(format!(
                    "Verification failed on block {i}."
                )));
            }
        }
    }
    let final_data = read(portal)?;
    if final_data[..32] != target[..32] {
        return Err(changed());
    }
    for i in (8..64).filter(|i| i % 4 != 3) {
        if final_data[16 * i..16 * i + 16] != target[16 * i..16 * i + 16] {
            return Err(changed());
        }
    }
    Ok(())
}

pub(crate) struct Hid {
    usb: Usb,
    base: Option<u8>,
    slot: u8,
}

impl Device {
    pub fn rainbow(&self) -> io::Result<()> {
        let mut hid = self.connect(0)?;
        for [r, g, b] in [
            [255, 0, 0],
            [255, 120, 0],
            [255, 255, 0],
            [0, 255, 0],
            [0, 140, 255],
            [120, 0, 255],
            [255, 255, 255],
        ] {
            hid.send(&[b'C', r, g, b])?;
            thread::sleep(Duration::from_millis(220));
        }
        Ok(())
    }

    fn connect(&self, slot: u8) -> io::Result<Hid> {
        Ok(Hid {
            usb: self.transport()?,
            base: None,
            slot,
        })
    }

    pub fn open(&self, slot: u8) -> io::Result<Hid> {
        let mut hid = self.connect(slot)?;
        hid.send(b"R")?;
        thread::sleep(Duration::from_millis(50));
        hid.send(&[b'A', 1])?;
        hid.slot = hid.find_figure(slot)?;
        Ok(hid)
    }
}

impl Hid {
    fn send(&mut self, command: &[u8]) -> io::Result<()> {
        self.usb.send(command)
    }

    fn find_figure(&mut self, ordinal: u8) -> io::Result<u8> {
        let start = Instant::now();
        let mut last = None;
        let mut report = [0; 64];
        while start.elapsed() < Duration::from_secs(2) {
            let n = match self.usb.receive(&mut report, 100) {
                Err(e) if e.kind() == io::ErrorKind::TimedOut => continue,
                other => other?,
            };
            if let Some(indices) = occupied(&report[..n]) {
                // Allow the reader to enumerate both halves before choosing.
                if start.elapsed() >= Duration::from_millis(500) && last.as_ref() == Some(&indices)
                {
                    if let Some(&index) = indices.get(usize::from(ordinal)) {
                        return Ok(index);
                    }
                }
                last = Some(indices);
            }
        }
        match last {
            // Some models only send query responses.
            None => Ok(ordinal),
            Some(indices) if indices.is_empty() => Err(io::Error::other(
                "Portal reports no figures. Center one figure on the portal and retry.",
            )),
            Some(indices) => indices
                .get(usize::from(ordinal))
                .copied()
                .ok_or_else(|| io::Error::other("Only one figure detected. Select Slot 1.")),
        }
    }

    fn exchange(&mut self, cmd: [u8; 3]) -> io::Result<Reply> {
        self.send(&cmd)?;
        let until = Instant::now() + Duration::from_millis(750);
        let mut report = [0; 64];
        while Instant::now() < until {
            let ms = until
                .saturating_duration_since(Instant::now())
                .as_millis()
                .max(1) as u32;
            let n = match self.usb.receive(&mut report, ms) {
                Err(e) if e.kind() == io::ErrorKind::TimedOut => break,
                other => other?,
            };
            if let Some(indices) = occupied(&report[..n]) {
                if !indices.contains(&self.slot) {
                    return Err(changed());
                }
            }
            if let Some(reply) = query_reply(&report[..n], self.slot, cmd[2])? {
                return Ok(reply);
            }
        }
        Ok(Reply::Timeout)
    }
}

// Presence is the low bit of each two-bit status. The high bit signals
// insertion or removal. Physical indices need not be consecutive.
fn occupied(report: &[u8]) -> Option<Vec<u8>> {
    let [b'S', a, b, c, d, ..] = report else {
        return None;
    };
    let status = u32::from_le_bytes([*a, *b, *c, *d]);
    Some(
        (0..16)
            .filter(|i| status & (1u32 << (2 * i)) != 0)
            .collect(),
    )
}

#[derive(Debug, PartialEq, Eq)]
enum Reply {
    Data(Block),
    Rejected(u8),
    Timeout,
}

fn query(
    index: u8,
    block: u8,
    base: Option<u8>,
    mut exchange: impl FnMut([u8; 3]) -> io::Result<Reply>,
) -> io::Result<(Block, u8)> {
    let mut rejection = None;
    // Probe the legacy address only during the first read. Keep the
    // selected device address fixed for all subsequent reads and writes.
    for prefix in [0x10, 0x20, 0x10] {
        let prefix = base.unwrap_or(prefix);
        match exchange([b'Q', prefix + index, block])? {
            Reply::Data(data) => return Ok((data, prefix)),
            Reply::Rejected(code) => rejection = Some(code),
            Reply::Timeout => {}
        }
        thread::sleep(Duration::from_millis(60));
    }
    if let Some(code) = rejection {
        return Err(io::Error::other(format!(
            "Portal rejected block {block} at hardware index {index} (Q status 0x{code:02X}) after 3 attempts."
        )));
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        format!("No reply for hardware index {index}, block {block} after 3 attempts."),
    ))
}

fn query_reply(report: &[u8], slot: u8, block: u8) -> io::Result<Option<Reply>> {
    let [b'Q', address, index, payload @ ..] = report else {
        return Ok(None);
    };
    if *index != block {
        return Ok(None);
    }
    if *address < 0x10 {
        return Ok(Some(Reply::Rejected(*address)));
    }
    if *address != 0x10 + slot && *address != 0x20 + slot {
        return Ok(None);
    }
    let data = payload
        .first_chunk::<16>()
        .ok_or_else(|| io::Error::other("Truncated portal response."))?;
    Ok(Some(Reply::Data(*data)))
}

impl Portal for Hid {
    fn read(&mut self, block: u8) -> io::Result<Block> {
        let (data, base) = query(self.slot, block, self.base, |cmd| self.exchange(cmd))?;
        self.base = Some(base);
        Ok(data)
    }
    fn write(&mut self, block: u8, data: Block) -> io::Result<()> {
        if !(8..64).contains(&block) || block % 4 == 3 {
            return Err(io::Error::other("Protected block."));
        }
        let mut command = [0; 19];
        let base = self.base.ok_or_else(changed)?;
        command[..3].copy_from_slice(&[b'W', base + self.slot, block]);
        command[3..].copy_from_slice(&data);
        self.send(&command)?;
        thread::sleep(Duration::from_millis(100));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake {
        data: Vec<Block>,
        writes: Vec<u8>,
        reads: usize,
        replace: Option<usize>,
        fail: Option<io::ErrorKind>,
        ignore: bool,
    }
    impl Fake {
        fn new() -> Self {
            Self {
                data: vec![[0; 16]; 64],
                ..Self::default()
            }
        }
    }
    impl Portal for Fake {
        fn read(&mut self, i: u8) -> io::Result<Block> {
            self.reads += 1;
            if self.replace == Some(self.reads) {
                self.data[0][0] = 42;
            }
            Ok(self.data[i as usize])
        }
        fn write(&mut self, i: u8, data: Block) -> io::Result<()> {
            if let Some(kind) = self.fail {
                return Err(kind.into());
            }
            self.writes.push(i);
            if !self.ignore {
                self.data[i as usize] = data;
            }
            Ok(())
        }
    }
    #[test]
    fn protected_and_unchanged_blocks_are_skipped() {
        let mut fake = Fake::new();
        let mut target = [0; 1024];
        for i in [3, 5, 8, 9, 11, 36, 37] {
            target[16 * i] = 1
        }
        write(&mut fake, &target, 0).unwrap();
        assert_eq!(fake.writes, [37, 36, 9, 8]);
    }
    #[test]
    fn replacement_during_read_or_write_aborts() {
        let mut f = Fake::new();
        f.replace = Some(20);
        assert!(read(&mut f).is_err());
        let mut f = Fake::new();
        f.replace = Some(66);
        let mut target = [0; 1024];
        target[128] = 3;
        assert!(write(&mut f, &target, 0).is_err());
        assert!(f.writes.is_empty());
    }
    #[test]
    fn unplug_timeout_and_silent_failure() {
        let mut target = [0; 1024];
        target[128] = 3;
        for kind in [
            Some(io::ErrorKind::NotConnected),
            Some(io::ErrorKind::TimedOut),
            None,
        ] {
            let mut f = Fake::new();
            f.fail = kind;
            f.ignore = true;
            assert!(write(&mut f, &target, 0).is_err());
            assert_eq!(target[128], 3);
        }
    }
}

#[test]
fn match_only_the_requested_usb_reply() {
    for report in [b"S".as_slice(), b"R", b"A", b"Q\x10\x03", b"Q\x11\x00"] {
        assert_eq!(query_reply(report, 0, 0).unwrap(), None);
    }
    assert!(query_reply(b"Q\x10\x00", 0, 0).is_err());
    assert_eq!(
        query_reply(b"Q\x01\x00", 0, 0).unwrap(),
        Some(Reply::Rejected(1))
    );
    let mut report = [0x42; 32];
    report[..3].copy_from_slice(&[b'Q', 0x10, 0]);
    assert_eq!(
        query_reply(&report, 0, 0).unwrap(),
        Some(Reply::Data([0x42; 16]))
    );
}

#[test]
fn sparse_positions_and_retry() {
    assert_eq!(occupied(b"S\x02\x03\x00\x40"), Some(vec![4, 15]));
    assert_eq!(occupied(b"S\x00\x00\x00\x00"), Some(vec![]));
    assert_eq!(occupied(b"S\x01"), None);
    let mut commands = Vec::new();
    let result = query(4, 0, None, |cmd| {
        commands.push(cmd);
        if commands.len() == 1 {
            Ok(Reply::Rejected(1))
        } else {
            Ok(Reply::Data([42; 16]))
        }
    })
    .unwrap();
    assert_eq!(commands, [[b'Q', 0x14, 0], [b'Q', 0x24, 0]]);
    assert_eq!(result, ([42; 16], 0x20));
}

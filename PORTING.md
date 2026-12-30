# Porting notes

The baseline is [SkyEditGUI revision 45f17b7](https://github.com/hegyak/SkyEditGUI/tree/45f17b776992e909b4a92e67110ed653f8616210/SkyReader-GUI) from the supplied source archive. The original is a VB.NET Windows Forms application. The Rust executable targets Linux, macOS and Windows. It uses small native bindings in `gtk.rs`, `linux.rs`, `hidapi.rs` and `codec.rs`. All GTK state stays on the main thread. A single foreground operation can be outstanding, with its own channel and disabled document controls. Device monitoring runs independently.

## Behavior map

| Original area | Rust implementation | Coverage |
| --- | --- | --- |
| frmMain, frmLog, Area, FigureIO | main.rs, editor.rs, window.ui, empty.ui, files.rs | Open, clear, reset, undo, validation, status, file and device actions, save areas |
| AES, FigureIO block conversion | codec.rs | OpenSSL EVP, preserved headers and trailers, exact encrypted and decrypted round trips |
| CRC16CCITT, Figures area selection | checksum.rs, Figure::active, Figure::apply | Header, serial XOR, per-area checks and sequence numbers |
| Figures identification, selection | catalog.rs, data/figures.tsv | Little-endian character and variant IDs, generation locks |
| Gold, Exp, Hero, Challenges, Nickname, Skills, Hats, System_ID, Web_Code | figure.rs and data/hats.tsv | Character fields and formatted web code |
| frmVehicles, frmTraps | Form::vehicle, Form::trap, write_field, data/*.tsv | Cosmetics, gearbits and villain slots |
| frmCrystals, items | Kind::Crystal and Kind::Other | Identification and backup only |
| DeviceManagement, Hid, hidControl, Portal | portal.rs, linux.rs, hidapi.rs | Linux sysfs and libusb, macOS and Windows HIDAPI, HID reports, two figure slots, one-shot light cycle |
| MiFare, Figures.Fixing_Bytes | No access-control rewriting | Original sector trailers are preserved. Device writes are limited to data blocks. |
| Test.vb, Extra and debug controls | Rust regression tests and static data | Upstream development utilities include list generators. No executable assertion suite was present. |

## Compatibility decisions

* The original checks both names for non-ASCII text to infer encryption. This port requires two matching area checks in one copy or a valid header and empty payload. UTF-16 nicknames can span the physical gap without overwriting the first byte of a sector trailer. The limit is 15 UTF-16 code units.
* Keep the original preference for the higher sequence and area A on ties, with an exception for 255 rolling to zero. Prefer a valid copy if only one passes CRC types 1–3. When sealing would make stale data active, adjust sequence numbers to preserve the originally selected copy.
* Preserve untouched bytes and original counters on no-op exports. Edits patch the changed fields in both areas. Explicit XP changes clear all obsolete higher-level counters. Unchanged paths and multi-game hats are preserved. Selecting a hat clears the other game slots. The system selector retains the upstream two-byte encoding.
* Only known pre-Imaginators character pairs can be substituted in files. Serial randomization changes only the exported serial and header checks before encoding. Portal writes always require exact first-32-byte equality. No access keys are generated or modified.
* The original trap checksum is marked suspect. Trap CRC 3 covers all remaining logical data after offset 0x40. There is no separate CRC 4 over a villain. Crystal checksum information is provisional. No crystal editing is offered.
* The original can loop forever waiting for a portal response. Reads use the [USB status bitmap](https://github-wiki-see.page/m/tresni/PoweredPortals/wiki/USB-Protocols) to resolve sparse figure indices. Queries check the index, block, response length and deadline and retry rejected requests. Writes recheck the selected figure and verify data using readback. A failed transfer cannot roll back already-written hardware blocks. A failed file operation leaves the current snapshot and pending inputs in place.
* The original identification and accessory tables are from the supplied VB files. Figure IDs were cross-checked and extended with [Texthead1’s ID list](https://github.com/Texthead1/Skylander-IDs). Catalog names and variants may still differ from retail labels. The [Skylander format tables](https://skylandersnfc.github.io/Docs/Skylander_Format/) and [PortalSync field notes](https://github.com/rhsts/portalsync/blob/main/docs/FIGURE_FORMAT.md) informed trap checksums, vehicle limits and header interpretation. The portal protocol was cross-checked against [SkyReader](https://github.com/silicontrip/SkyReader) and [Dolphin's Skylander implementation](https://github.com/dolphin-emu/dolphin/blob/master/Source/Core/Core/IOS/USB/Emulated/Skylanders/Skylander.cpp).

## Verification

Run `make check` for formatting, Clippy with warnings denied and the display-independent tests. Run `cargo test --locked --workspace -- --include-ignored --test-threads=1` with a focused Linux graphical session for the complete set. Run the release executable with `--smoke-test` to exercise GTK on the main thread on each OS, including macOS. This mode uses synthetic data and skips portal discovery.

* Figure tests cover exact byte ranges, no-op conversion, an independently calculated encrypted block, UTF-16 across a trailer, level thresholds, rejected ranges and sizes, unknown figures, protected IDs, checksum repair, wraparound, vehicle fields and trap slots.
* In-memory portal tests cover removal, replacement, timeouts, ignored writes, block order and skipped ranges. They never access a physical device.
* The GTK test changes widgets, traverses focus, saves and reopens an encrypted backup, dismisses a dialog, and verifies pending edits survive failed operations and stale results.
* A Linux test double exercises the Windows and macOS HIDAPI adapter, including control report framing, timeouts and handle cleanup. Both adapters share the slot selection, read, write and verification logic in `portal.rs`.
* Local Linux verification passed with Rust 1.98.1, GTK 4.20.4, Libadwaita 1.8.7 and OpenSSL 3.5.9. The 24 checks include the GTK test on an isolated Wayland display and the HIDAPI test double. The release executable also passed the GUI smoke test.
* The user confirmed successful Linux USB reads and edits with in-game verification before the platform split. Windows and macOS builds, packaging and real USB transfers remain unverified. For each native test, read a figure, save a backup, check its ID and serial, then verify a small edit by reading again and checking in game.

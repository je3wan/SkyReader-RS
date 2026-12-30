# SkyReader for Linux, macOS and Windows

A native Rust, GTK4 and Libadwaita port of [hegyak’s SkyEditGUI](https://github.com/hegyak/SkyEditGUI). Open a 1 KB figure backup, make changes, and use **Save As** to write an encrypted or decrypted copy.

**Keep an untouched backup before editing.** A user confirmed portal reads, edits and in-game use on Linux. Windows and macOS builds and physical portal access still need native verification. A cable fault or a figure moved during a write can leave a partial save.

![SkyReader character editor on Linux with synthetic figure data](docs/skyreader.png)

## Build and run

Use Rust 1.85+ on each platform. Run the commands from the project directory. The [native build workflow](.github/workflows/native.yml) builds, tests and packages each target on its own OS. The packaged builds run a GUI smoke test with synthetic data before upload.

### Linux

Use Linux with a Wayland or X11 desktop and the development packages for Libadwaita 1.5+, GTK4, GdkPixbuf, GLib, libusb 1.0.23+ and OpenSSL 3. The app links directly to the system libraries. Cargo needs no network access. The optional Make targets also use Make and pkg-config.

```sh
cargo build --release --locked
./target/release/skyreader
# Or open a local dump directly
./target/release/skyreader /path/to/figure.bin
```

For a per-user desktop entry, run `make install` and ensure `$HOME/.local/bin` is on your desktop session's PATH. The application does not need the upstream ZIP at runtime.

### macOS

GitHub Actions builds two separate apps. Download `SkyReader-macOS-X64` for Intel Macs or `SkyReader-macOS-ARM64` for Apple Silicon.

Install Rust and Homebrew, then build for the current Mac architecture.

```sh
brew install libadwaita hidapi openssl@3 adwaita-icon-theme dylibbundler
cargo build --release --locked
bash packaging/macos.sh
open target/SkyReader.app
```

The script also creates an architecture-specific ZIP under `target`. The app uses an ad hoc signature and has no Apple notarization.

### Windows x64

Install Rust via rustup and install MSYS2. In PowerShell, run `rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal`. Then use the MSYS2 **UCRT64** shell.

```bash
export PATH="$HOME/.cargo/bin:$(cygpath -u "$USERPROFILE")/.cargo/bin:$PATH"
pacman -S --needed zip mingw-w64-ucrt-x86_64-{gcc,libadwaita,adwaita-icon-theme,hidapi,openssl}
export RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu
export SKYREADER_LIB_DIR="$(cygpath -am "$MINGW_PREFIX/lib")"
cargo build --release --locked
bash packaging/windows.sh
```

Extract the entire unsigned `target/SkyReader-Windows-x64.zip` and launch `SkyReader/bin/SkyReader.exe`. Keep the DLLs and share directory alongside the application in their extracted locations.

## Editing

On macOS, use **Command** in place of **Ctrl** for the shortcuts below.

* Open a file with **Ctrl+O**. Size and checksums determine whether the file can be read. An invalid file leaves the current editor intact.
* Characters support Unicode nicknames, hats, fairy path, level, exact XP, gold, hero points, the 32-bit heroic challenge mask and system selection. Choosing a level sets its minimum XP. Changing the path unlocks the selected set of skills and requires level 10. Reset clears progress, hat and path. It keeps the nickname.
* Vehicles support gearbits, decoration, topper, neon and shout. Traps have six villain slots with nickname, evolved state, hat and trinket. Set the captured count and primary variant explicitly.
* Scroll down for the IDs, serial number, web code, active save area and checksum results. For eligible characters, the searchable identity list and serial randomization apply to file exports only. The original serial is the default. A backup with a different header cannot be restored to the original figure using the portal.
* **Ctrl+S** opens Save As. Select the encoding and destination. Use the undo arrow to discard all pending changes, the eject button to close the figure, or **Ctrl+W** to close the window. Closing or replacing an edited document prompts for confirmation.
* For damaged saves, an explicit repair recomputes checksums. Edits also recompute them on export. Repair cannot reconstruct missing data.

## USB portal

The app automatically looks for a non-Xbox USB Portal of Power with VID/PID `1430:0150`. On Windows and macOS, SkyReader uses the system HID driver via [HIDAPI 0.15 or later](https://github.com/libusb/hidapi/blob/hidapi-0.15.0/hidapi/hidapi.h). Close other programs using the portal. On Windows, keep the standard HID driver installed.

**Linux only** — SkyReader uses libusb with HID control transfers. Run the permission setup again if you previously installed the hidraw rule. For a permission error on a system using udev and logind, run the following once from the project directory as your desktop user. It installs the device-specific rule using sudo, reloads udev and checks access to matching connected portals.

```sh
make portal-access
```

Use one figure or one Swap Force pair at a time. Select **Slot 1** for a single figure. For a pair, slots 1 and 2 follow the occupied hardware indices in ascending order. Choose **Read**. Check the ID and serial number before writing. **Write** requires confirmation and a matching header. It skips header blocks, sector trailers and unchanged blocks, and checks the result by reading it back. A portal write leaves the file's unsaved state intact. The color button cycles the lights once.

## Coverage and limits

The catalog contains 653 figure and variant pairs. Known but uninitialized figures, unknown IDs, Creation Crystals and non-character items are inspection and backup only. Imaginators identity changes, 2 KB Maxlander pairs, Xbox portals, external NFC writers and vehicle mods are unsupported. Files with neither a recognizable save area nor a valid empty layout are rejected. Only local filesystem paths are supported.

See [PORTING.md](PORTING.md) for compatibility choices, sources and verification. Distributed under [GPLv3](LICENSE).

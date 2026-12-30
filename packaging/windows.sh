#!/usr/bin/env bash
# Run in MSYS2 UCRT64 with the Rust GNU toolchain.
set -euo pipefail
: "${MINGW_PREFIX:?Run in the MSYS2 UCRT64 shell}"
root=target/windows/SkyReader
bin="$root/bin"
mkdir -p "$bin" "$root/share/icons"
cp target/release/skyreader.exe "$bin/SkyReader.exe"
cp LICENSE README.md "$root/"
# Follow DLL imports recursively. System DLLs come from Windows.
declare -A libs
while IFS= read -r file; do
    name=${file##*/}
    libs[${name,,}]=$file
done < <(find "$MINGW_PREFIX/bin" -maxdepth 1 -iname '*.dll')
bundle() {
    local line name dep
    while IFS= read -r line; do
        [[ $line == *'DLL Name: '* ]] || continue
        name=${line##*DLL Name: }
        name=${name%$'\r'}
        dep=${libs[${name,,}]-}
        if [[ -n "$dep" && ! -f "$bin/${dep##*/}" ]]; then
            cp "$dep" "$bin/"
            bundle "$dep"
        fi
    done < <(objdump -p "$1")
}
bundle "$bin/SkyReader.exe"
cp -r "$MINGW_PREFIX/share/glib-2.0" "$root/share/"
glib-compile-schemas "$root/share/glib-2.0/schemas"
cp -r "$MINGW_PREFIX/share/icons/"{Adwaita,hicolor} "$root/share/icons/"
if [[ -d "$MINGW_PREFIX/share/licenses" ]]; then
    cp -r "$MINGW_PREFIX/share/licenses" "$root/share/"
fi
# Test without access to the build environment's DLL search path.
PATH="/c/Windows/System32:/c/Windows" "$bin/SkyReader.exe" --smoke-test
(cd target/windows && zip -qr ../SkyReader-Windows-x64.zip SkyReader)

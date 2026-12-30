#!/usr/bin/env bash
# Build a Finder-launchable application with local copies of the native libraries.
set -euo pipefail
app=target/SkyReader.app
prefix=$(brew --prefix)
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp LICENSE README.md "$app/Contents/Resources/"
exe="$app/Contents/MacOS/SkyReader"
cp target/release/skyreader "$exe"
dylibbundler -od -b -x "$exe" -d "$app/Contents/Frameworks/" -p '@executable_path/../Frameworks/'
resources="$app/Contents/Resources"
mkdir -p "$resources/share/icons" "$resources/share/glib-2.0/schemas"
cp -RL "$prefix/share/icons/Adwaita" "$prefix/share/icons/hicolor" "$resources/share/icons/"
cp -L "$prefix"/share/glib-2.0/schemas/*.xml "$resources/share/glib-2.0/schemas/"
glib-compile-schemas "$resources/share/glib-2.0/schemas"
# Include the upstream notices from the bundled Homebrew kegs.
for dep in $(brew deps libadwaita hidapi openssl@3 adwaita-icon-theme) libadwaita hidapi openssl@3 adwaita-icon-theme; do
    keg="$prefix/opt/$dep"
    for notice in "$keg"/{COPYING,LICENSE,LICENCE,NOTICE}*; do
        if [[ -f "$notice" ]]; then
            mkdir -p "$resources/licenses/$dep"
            cp "$notice" "$resources/licenses/$dep/"
        fi
    done
done
cat >"$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>SkyReader</string>
<key>CFBundleIdentifier</key><string>io.github.skyreader.SkyReader</string>
<key>CFBundleExecutable</key><string>SkyReader</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
for lib in "$app"/Contents/Frameworks/*.dylib; do
    codesign --force --sign - "$lib"
done
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
"$app/Contents/MacOS/SkyReader" --smoke-test
ditto -c -k --keepParent "$app" "target/SkyReader-macOS-$(uname -m).zip"

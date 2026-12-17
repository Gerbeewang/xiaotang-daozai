#!/bin/bash
# 仅在打包机从仓库固定版本构建，运行时无需下载或安装其他工具。
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
contents="$(cd "$1" && pwd)"
cd "$root/vendor/mediaremote-adapter"
fw="$contents/Frameworks/MediaRemoteAdapter.framework"
ver="$fw/Versions/A"
mkdir -p "$ver/Resources" "$contents/Resources"
/usr/bin/clang -mmacosx-version-min=11.0 -fobjc-arc -fvisibility=default -dynamiclib -O2 \
    -install_name '@rpath/MediaRemoteAdapter.framework/Versions/A/MediaRemoteAdapter' \
    -Iinclude -Isrc src/adapter/*.m src/private/*.m src/utility/*.m \
    -framework Foundation -framework AppKit -framework UniformTypeIdentifiers \
    -o "$ver/MediaRemoteAdapter"
cat >"$ver/Resources/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.vandenbe.MediaRemoteAdapter</string>
<key>CFBundleName</key><string>MediaRemoteAdapter</string>
<key>CFBundleExecutable</key><string>MediaRemoteAdapter</string>
<key>CFBundleVersion</key><string>0.1.0</string>
<key>CFBundlePackageType</key><string>FMWK</string>
</dict></plist>
PLIST
ln -sfn A "$fw/Versions/Current"
ln -sfn Versions/Current/MediaRemoteAdapter "$fw/MediaRemoteAdapter"
ln -sfn Versions/Current/Resources "$fw/Resources"
/usr/bin/codesign --force --sign - "$fw"
/usr/bin/codesign --verify --strict "$fw"
/usr/bin/install -m 644 bin/mediaremote-adapter.pl "$contents/Resources/mediaremote-adapter.pl"

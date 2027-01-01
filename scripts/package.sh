#!/bin/bash
# Сборка и упаковка dist/Дела.app (arm64, без внешних зависимостей).
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release
APP="dist/Дела.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/Sounds"
cp target/release/dela "$APP/Contents/MacOS/dela"
cp sounds/*.wav "$APP/Contents/Resources/Sounds/"
cp assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
cp packaging/Info.plist "$APP/Contents/Info.plist"
chmod +x "$APP/Contents/MacOS/dela"
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
echo "Готово: $APP"
du -sh "$APP"

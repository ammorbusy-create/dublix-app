#!/bin/bash
# Dublix'ni Mac'da yig'ish: Apple Silicon va Intel uchun 2 ta .dmg.
# Ishlatish (Terminal'da, shu papkada):  bash build-mac.sh
# Natija: Ish stolidagi "Dublix-build" papkasi.
set -e
cd "$(dirname "$0")"
ROOT="$(pwd)"
OUT="$HOME/Desktop/Dublix-build"

echo "== 1/4 Kerakli dasturlar tekshirilmoqda"
xcode-select -p >/dev/null 2>&1 || { echo "Xcode Command Line Tools yo'q. O'rnating:  xcode-select --install  va qayta ishga tushiring."; exit 1; }
command -v node >/dev/null || { echo "Node.js yo'q. https://nodejs.org dan LTS versiyani o'rnating."; exit 1; }
command -v cmake >/dev/null || { command -v brew >/dev/null && brew install cmake || { echo "cmake yo'q:  brew install cmake"; exit 1; }; }
if ! command -v cargo >/dev/null; then
  [ -f "$HOME/.cargo/env" ] || curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  . "$HOME/.cargo/env"
fi
rustup target add aarch64-apple-darwin x86_64-apple-darwin

echo "== 2/4 Kutubxonalar o'rnatilmoqda"
cd "$ROOT/app"
npm ci

mkdir -p "$OUT"
VERSION=$(node -p "require('./src-tauri/tauri.conf.json').version")
for T in aarch64-apple-darwin x86_64-apple-darwin; do
  echo "== 3/4 $T: ffmpeg, yt-dlp, whisper tayyorlanmoqda"
  TAURI_ENV_TARGET_TRIPLE=$T npm run prepare-assets
  echo "== 4/4 $T: ilova yig'ilmoqda (birinchi marta 10-20 daqiqa)"
  ok=0
  for attempt in 1 2 3; do
    if TAURI_ENV_TARGET_TRIPLE=$T npx tauri build --target $T --bundles dmg; then ok=1; break; fi
    hdiutil info 2>/dev/null | grep -oE '/dev/disk[0-9]+' | sort -u | xargs -n1 hdiutil detach -force 2>/dev/null || true
    sleep 10
  done
  [ $ok = 1 ] || { echo "XATO: $T yig'ilmadi"; exit 1; }
  cp src-tauri/target/$T/release/bundle/dmg/*.dmg "$OUT/"
done

echo ""
echo "TAYYOR (v$VERSION). Fayllar: $OUT"
ls -lh "$OUT"
open "$OUT"

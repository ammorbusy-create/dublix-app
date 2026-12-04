#!/bin/bash
# Dublix: macOS uchun .dmg fayllarini O'Z MAC'INGIZDA yig'ish (GitHub daqiqalarini tejaydi).
#   bash app/scripts/build-mac.sh            -> ikkala .dmg (Apple Silicon + Intel) mac-build/ papkasiga
#   bash app/scripts/build-mac.sh --upload   -> + public "dublix-releases" sahifasiga yuklash
set -euo pipefail
cd "$(dirname "$0")/.."                       # app/
APP_DIR="$PWD"
OUT="$(cd .. && pwd)/mac-build"
PUBLIC_REPO="${DUBLIX_PUBLIC_REPO:-ammorbusy-create/dublix-releases}"
UPLOAD=0; [ "${1:-}" = "--upload" ] && UPLOAD=1

say() { printf "\n\033[1m▶ %s\033[0m\n" "$*"; }
die() { printf "\n\033[31m✖ %s\033[0m\n" "$*"; exit 1; }

[ "$(uname)" = "Darwin" ] || die "Bu skript faqat macOS'da ishlaydi."

say "1/5 Kerakli dasturlarni tekshirish"
xcode-select -p >/dev/null 2>&1 || { xcode-select --install || true; die "Xcode Command Line Tools o'rnatilmoqda. Tugagach, skriptni qayta ishga tushiring."; }
command -v node >/dev/null || die "Node.js topilmadi: https://nodejs.org dan o'rnating (LTS)."
command -v python3 >/dev/null || die "python3 topilmadi (Xcode Command Line Tools bilan keladi)."
if ! command -v cargo >/dev/null; then
  [ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"
fi
if ! command -v cargo >/dev/null; then
  say "Rust o'rnatilmoqda (bir marta, ~2 daqiqa)"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  source "$HOME/.cargo/env"
fi
rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
echo "node $(node --version) · $(rustc --version)"

say "2/5 npm paketlari"
npm ci --no-audit --no-fund

VERSION=$(node -p "require('./src-tauri/tauri.conf.json').version")
HOST=$(rustc -vV | sed -n 's/host: //p')
mkdir -p "$OUT"
rm -f "$OUT"/Dublix_*.dmg "$OUT"/selftest-*.txt

i=3
for T in aarch64-apple-darwin x86_64-apple-darwin; do
  say "$i/5 Yig'ish: $T (v$VERSION)"
  TAURI_ENV_TARGET_TRIPLE=$T npm run --silent prepare-assets
  ok=0
  for attempt in 1 2 3; do   # .dmg yasashda ba'zan "hdiutil: Resource busy" bo'ladi
    if npx tauri build --target "$T" --bundles dmg; then ok=1; break; fi
    echo "  .dmg yasash qayta urinilmoqda ($attempt/3)…"; sleep 10
  done
  [ $ok = 1 ] || die "$T yig'ilmadi."
  cp src-tauri/target/"$T"/release/bundle/dmg/*.dmg "$OUT/"
  if [ "$T" = "$HOST" ]; then   # shu Mac arxitekturasida ilovani ishga tushirib tekshiramiz
    APP=$(ls -d src-tauri/target/"$T"/release/bundle/macos/*.app | head -1)
    BIN=""
    for f in "$APP"/Contents/MacOS/*; do
      case "$(basename "$f")" in ffmpeg|yt-dlp) ;; *) BIN="$f"; break ;; esac
    done
    "$BIN" --selftest "$OUT/selftest-$T.txt" || { cat "$OUT/selftest-$T.txt"; die "Selftest o'tmadi ($T)"; }
    cat "$OUT/selftest-$T.txt"
  fi
  i=$((i + 1))
done

ls -lh "$OUT"/*.dmg
if [ $UPLOAD = 0 ]; then
  say "Tayyor: $OUT"
  echo "Public sahifaga yuklash uchun: bash app/scripts/build-mac.sh --upload"
  exit 0
fi

say "Public sahifaga yuklash: $PUBLIC_REPO · v$VERSION"
TOKEN="${DUBLIX_RELEASE_TOKEN:-}"
if [ -z "$TOKEN" ]; then read -rsp "GitHub token (dublix-releases uchun, ko'rinmaydi): " TOKEN; echo; fi
API="https://api.github.com/repos/$PUBLIC_REPO"
H=(-H "Authorization: Bearer $TOKEN" -H "Accept: application/vnd.github+json")
REL=$(curl -sf "${H[@]}" "$API/releases/tags/v$VERSION" || true)
if [ -z "$REL" ]; then
  NOTES=$(python3 -c "import json,sys;print(json.dumps(open(sys.argv[1]).read()))" "$APP_DIR/../.github/release-notes.md")
  REL=$(curl -sf "${H[@]}" -X POST "$API/releases" -d "{\"tag_name\":\"v$VERSION\",\"name\":\"Dublix v$VERSION\",\"body\":$NOTES}") || die "Release yaratib bo'lmadi (token huquqini tekshiring)."
fi
RID=$(printf '%s' "$REL" | python3 -c "import json,sys;print(json.load(sys.stdin)['id'])")
for F in "$OUT"/*.dmg; do
  NAME=$(basename "$F")
  OLD=$(printf '%s' "$REL" | python3 -c "import json,sys;print(next((a['id'] for a in json.load(sys.stdin).get('assets',[]) if a['name']==sys.argv[1]),''))" "$NAME")
  [ -n "$OLD" ] && curl -sf "${H[@]}" -X DELETE "$API/releases/assets/$OLD" >/dev/null
  echo "  yuklanmoqda: $NAME"
  curl -sf "${H[@]}" -H "Content-Type: application/octet-stream" --data-binary @"$F" \
    "https://uploads.github.com/repos/$PUBLIC_REPO/releases/$RID/assets?name=$NAME" >/dev/null || die "$NAME yuklanmadi."
done
say "Tayyor! https://github.com/$PUBLIC_REPO/releases/tag/v$VERSION"

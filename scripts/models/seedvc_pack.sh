#!/usr/bin/env bash
# Seed-VC (GPL-3.0) kodidan ilova yuklab oladigan kichik paket yasaydi: seedvc-code-<qisqa commit>.zip
# Faqat ikki o'zgarish (DUBLIX_README.txt ga qarang). Model og'irliklari bu yerda emas — Hugging Face'dan yuklanadi.
set -euo pipefail
SHA=51383efd921027683c89e5348211d93ff12ac2a8
OUT=${1:-out}
mkdir -p "$OUT"
W=$(mktemp -d)
git -C "$W" init -q src && git -C "$W/src" fetch -q --depth 1 https://github.com/Plachtaa/seed-vc "$SHA" && git -C "$W/src" checkout -q FETCH_HEAD
P="$W/pkg"
mkdir -p "$P/dac/nn"
cp -r "$W/src/modules" "$W/src/hf_utils.py" "$W/src/LICENSE" "$P/"
find "$P" -name __pycache__ -prune -exec rm -rf {} +
F="$P/modules/bigvgan/bigvgan.py"
grep -q "proxies: Optional\[Dict\]," "$F"
sed -i 's/proxies: Optional\[Dict\],/proxies: Optional[Dict] = None,/; s/resume_download: bool,/resume_download: bool = False,/' "$F"
grep -q "resume_download: bool = False," "$F"
: > "$P/dac/__init__.py"
: > "$P/dac/nn/__init__.py"
cat > "$P/dac/nn/quantize.py" <<'PY'
class VectorQuantize:  # Dublix: seed-uvit-whisper-small-wavenet uni ishlatmaydi (vector_quantize: false)
    def __init__(self, *a, **k):
        raise NotImplementedError("dac VectorQuantize kerak emas")
PY
cat > "$P/DUBLIX_README.txt" <<TXT
Seed-VC (https://github.com/Plachtaa/seed-vc), commit $SHA, GPL-3.0 (LICENSE).
Dublix uchun o'zgarishlar:
  1. modules/bigvgan/bigvgan.py: _from_pretrained() da proxies va resume_download ga standart qiymat berildi
     (yangi huggingface_hub ularni yubormaydi).
  2. dac/ — kichik o'rinbosar paket: bu konfiguratsiyada (vector_quantize: false) descript-audio-codec ishlatilmaydi.
Boshqa hech narsa o'zgartirilmagan. Asl manba kodi: yuqoridagi havoladagi commit.
TXT
(cd "$P" && zip -qr - .) > "$OUT/seedvc-code-${SHA:0:7}.zip"
rm -rf "$W"
ls -l "$OUT"

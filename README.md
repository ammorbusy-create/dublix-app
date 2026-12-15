# Dublix

Windows va macOS uchun video dublyaj ilovasi. v0.3.0 dan boshlab hamma ish (SRT, gapiruvchilarni ajratish, ovoz, klonlash, vokal ajratish, kesish, yig'ish) foydalanuvchi kompyuterida bajariladi — API kalitlari kerak emas. Tarjimani foydalanuvchi o'zi ChatGPT/Gemini/DeepSeek/Claude'da qiladi.

## Tuzilishi
```
app/      Desktop ilova (Tauri 2: Rust yadro + HTML/JS interfeys)
server/   Telegram bot + obuna API (PythonAnywhere uchun)
assets/   Ikonka (SVG)
.github/  Avtomatik build: Windows .exe, macOS .dmg (Apple Silicon + Intel)
```

## Dublyaj jarayoni
1. Video fayl yoki link orqali olinadi (link bo'lsa yt-dlp yuklaydi).
2. Butun video **Whisper large-v3** (whisper.cpp) bilan SRT qilinadi (so'z vaqtlari bilan); kerak bo'lsa **sherpa-onnx** gapiruvchilarni ajratadi.
3. Video 6 daqiqadan uzun bo'lsa, taxminan 5 daqiqalik partlarga bo'linadi. Kesish joyi doim SRT segmenti tugagan joy bo'ladi.
4. Partlar navbat bilan ishlanadi:
   1. **MDX-Net (Kim_Vocal_2, ONNX, CPU)** vokal va fonni ajratadi.
   2. Foydalanuvchi promptni AI'ga beradi — har bir segment vaqtiga sig'adigan tarjima qaytadi.
   3. **Edge TTS** yoki **Chatterbox** (klon) to'liq matnni o'qiydi; kerak bo'lsa **Chatterbox VC** ovozni gapiruvchining asl ovoziga o'tkazadi.
   4. TTS audiosi yana **Whisper** bilan SRT qilinadi. So'z vaqtlari bo'yicha audio tarjima segmentlariga kesiladi.
   5. Har bir segment uchun `f = TTS / slot` hisoblanadi:
      - `0.5 < f ≤ 1.5` bo'lsa, faqat audio tezlashadi yoki sekinlashadi;
      - aks holda maqsad uzunlik `(slot + TTS) / 2` olinadi va audio ham, video ham shu uzunlikka keltiriladi (50/50).
   6. Fon ovozi video bilan bir xil cho'ziladi. Hamma narsa FFmpeg bilan bitta partga yig'iladi.
5. Tayyor partlar darhol ko'rsatiladi, oxirida hammasi bitta videoga ulanadi.

## Yangi versiya chiqarish
1. `app/src-tauri/tauri.conf.json` dagi `version` ni oshiring (masalan `0.2.2`) va `main` ga push qiling.
2. Build (GitHub'da, uchala versiya: Windows + Mac Apple Silicon + Mac Intel, ~25 daqiqa):
   ```bash
   git push origin main:build
   ```
   Commit xabarida `[win]` bo'lsa — faqat Windows (Mac daqiqalari 10× hisoblanadi, tejash uchun).
   `RELEASE_TOKEN` qo'shilgan bo'lsa, fayllar avtomatik public `dublix-releases` ga ham chiqadi.
3. Allaqachon yig'ilgan versiyani public sahifaga qayta chiqarish (Linux'da, arzon):
   ```bash
   git push origin main:publish
   ```
4. Ixtiyoriy: Mac `.dmg` larni o'z Mac'ingizda yig'ish — `bash app/scripts/build-mac.sh --upload`.

### Bir martalik: token
GitHub → Settings → Developer settings → **Fine-grained tokens → Generate new token**: faqat `dublix-releases` repo, **Contents: Read and write**.
Shu tokenni **private** `dublix` repo → Settings → Secrets and variables → Actions → **New repository secret** → nom `RELEASE_TOKEN` ga qo'ying. `build-mac.sh --upload` ham shu tokenni so'raydi.

## Lokal ishga tushirish (dasturchi uchun)
```bash
cd app && npm install && npm run dev
```

## Litsenziyalar (ilova ichidagi uchinchi tomon dasturlari)
- **FFmpeg** (GPL, alohida dastur sifatida yonida turadi): https://ffmpeg.org, manba kodi https://ffmpeg.org/download.html
- **yt-dlp** (Unlicense)
- **ONNX Runtime** (MIT)
- **Kim_Vocal_2** MDX-Net modeli (Ultimate Vocal Remover jamoasi modellari)
- **whisper.cpp** (MIT), Whisper large-v3 vaznlari (MIT)
- **sherpa-onnx** (Apache-2.0), pyannote segmentation 3.0 (MIT), 3D-Speaker ERes2Net (Apache-2.0) — foydalanuvchi yuklab oladi
- **Chatterbox** TTS / VC (Resemble AI, MIT), PyTorch (BSD), uv (MIT/Apache-2.0) — "Dvigatel", foydalanuvchi yuklab oladi
- **Edge TTS** — Microsoft'ning onlayn "o'qib berish" xizmati (internet orqali)

Bu ro'yxat "About" yoki README orqali foydalanuvchiga ko'rsatilishi kerak.

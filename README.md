# Dublix

Windows va macOS uchun video dublyaj ilovasi. Foydalanuvchi o'z Replicate kalitini ulaydi. Og'ir ishlar (vokal ajratish, kesish, yig'ish) foydalanuvchi kompyuterida bajariladi.

## Tuzilishi
```
app/      Desktop ilova (Tauri 2: Rust yadro + HTML/JS interfeys)
server/   Telegram bot + obuna API (PythonAnywhere uchun)
assets/   Ikonka (SVG)
.github/  Avtomatik build: Windows .exe, macOS .dmg (Apple Silicon + Intel)
```

## Dublyaj jarayoni
1. Video fayl yoki link orqali olinadi (link bo'lsa yt-dlp yuklaydi).
2. Butun video **scribe-v2** bilan SRT qilinadi (so'z vaqtlari bilan).
3. Video 6 daqiqadan uzun bo'lsa, taxminan 5 daqiqalik partlarga bo'linadi. Kesish joyi doim SRT segmenti tugagan joy bo'ladi.
4. Partlar navbat bilan ishlanadi:
   1. **MDX-Net (Kim_Vocal_2, ONNX, CPU)** vokal va fonni ajratadi.
   2. **Gemini 3.1 Pro** har bir segmentni uning vaqtiga sig'adigan qilib tarjima qiladi.
   3. **Gemini 3.8 Flash TTS** tanlangan ovozda to'liq matnni o'qiydi.
   4. TTS audiosi yana **scribe-v2** bilan SRT qilinadi. So'z vaqtlari bo'yicha audio tarjima segmentlariga kesiladi.
   5. Har bir segment uchun `f = TTS / slot` hisoblanadi:
      - `0.5 < f ≤ 1.5` bo'lsa, faqat audio tezlashadi yoki sekinlashadi;
      - aks holda maqsad uzunlik `(slot + TTS) / 2` olinadi va audio ham, video ham shu uzunlikka keltiriladi (50/50).
   6. Fon ovozi video bilan bir xil cho'ziladi. Hamma narsa FFmpeg bilan bitta partga yig'iladi.
5. Tayyor partlar darhol ko'rsatiladi, oxirida hammasi bitta videoga ulanadi.

## Yangi versiya chiqarish
1. `app/src-tauri/tauri.conf.json` dagi `version` ni oshiring (masalan `0.2.2`) va `main` ga push qiling.
2. **Windows** (GitHub'da, ~10 daqiqa):
   ```bash
   git push origin main:build
   ```
   Commit xabarida `[mac]` bo'lsa, Mac versiyalari ham GitHub'da yig'iladi (qimmat: Mac daqiqalari 10× hisoblanadi).
3. **Mac** (o'z Mac'ingizda, tekin) — Terminal'da loyiha papkasida:
   ```bash
   bash app/scripts/build-mac.sh --upload
   ```
   Ikkala `.dmg` (Apple Silicon + Intel) yig'iladi, M-chipli Mac'da ilova ishga tushirib tekshiriladi va public sahifaga yuklanadi. Token so'raladi (pastda).
4. **Windows .exe ni public sahifaga** (Linux'da, arzon):
   ```bash
   git push origin main:publish
   ```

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

Bu ro'yxat "About" yoki README orqali foydalanuvchiga ko'rsatilishi kerak.

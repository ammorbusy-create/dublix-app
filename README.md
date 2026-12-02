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

## Bir martalik sozlash (GitHub)
1. Kod uchun **private** repo (masalan `dublix`), tayyor fayllar uchun **public** repo (masalan `dublix-releases`, bo'sh, faqat README bilan) oching.
2. **Fine-grained token** yarating: GitHub → Settings → Developer settings → Fine-grained tokens. Faqat `dublix-releases` repo uchun, ruxsati **Contents: Read and write**.
3. Private repo → Settings → Secrets and variables → Actions:
   - **Secret** `RELEASE_TOKEN` = yuqoridagi token
   - **Variables:**
     - `RELEASE_OWNER` = GitHub username'ingiz
     - `RELEASE_REPO` = `dublix-releases`
     - `DUBLIX_API_BASE` = `https://USERNAME.pythonanywhere.com`
     - `DUBLIX_BOT_URL` = `https://t.me/SIZNING_BOT`
4. Yangi versiya chiqarish:
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```
   Taxminan 20–30 daqiqada `dublix-releases` repo'ning **Releases** bo'limida `.exe` va `.dmg` fayllari paydo bo'ladi.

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

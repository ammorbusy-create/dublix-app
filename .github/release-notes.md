## 🆕 Yangi (v0.3.0) — hammasi kompyuteringizda
- **API kalitlari endi kerak emas.** Replicate, ElevenLabs va boshqa bulut xizmatlari olib tashlandi — SRT, ovoz va yig'ish kompyuteringizda ishlaydi.
- **Bitta rejim — «Oddiy dublyaj».** Tarjimani o'zingiz qilasiz: prompt nusxalanadi, ChatGPT / Gemini / DeepSeek / Claude tugmalari bor. Qolgani avtomatik.
- **Sozlamalar → Modellar:** har bir model nima uchunligi, hajmi, CPU/GPU tezligi; «Yuklab olish» / «O'chirish» va **«Tezlikni o'lchash»** (1 soatlik video qancha vaqt olishi shu kompyuterda o'lchanadi).
- **Gapiruvchilarni ajratish** (kompyuterda): har bir odamga alohida ovoz.
- **Ovozlar:** Edge TTS (o'zbek, rus, ingliz va 70+ til, bepul, internet orqali) va **Chatterbox** (23 til, asl ovozni klonlaydi).
- **Asl ovozga o'xshatish (Chatterbox VC):** tayyor ovoz har bir gapiruvchining videodagi o'z ovoziga o'tkaziladi — o'zbekchada ham ishlaydi (Edge + VC). Vaqt saqlanadi.
- **«SRT olish»:** tayyor video qaytadan SRT qilinadi, matn tarjimadan olinadi — subtitr vaqti aniq.
- **Yangiliklar, Tariflar va Yordam** bo'limlari ilovaning o'zida: narxlar botdagi bilan bir xil, yordam xabariga javob shu yerda chiqadi.

---

## ⬇️ Qaysi faylni yuklab olaman? / Какой файл скачать? / Which file?

| Kompyuter / Компьютер / Computer | Fayl / Файл / File |
|---|---|
| **Windows 10 / 11** | `Dublix_..._x64-setup.exe` |
| **Mac — Apple M1 / M2 / M3 / M4** | `Dublix_..._aarch64.dmg` |
| **Mac — Intel** | `Dublix_..._x64.dmg` |

Mac'ingiz qaysi ekanini bilish: ** → About This Mac** → *Chip: Apple M…* bo'lsa `aarch64`, *Processor: Intel* bo'lsa `x64`.

---

## 🇺🇿 O'rnatish va xavfsizlik ogohlantirishlari

Dublix pullik "kod imzolash" sertifikati bilan imzolanmagan, shuning uchun Windows va Mac **birinchi marta** ogohlantirish ko'rsatadi. Bu odatiy holat — quyidagicha o'tasiz (faqat bir marta).

### Windows
1. **Brauzer ogohlantirishi** (Chrome/Edge: *"odatda yuklab olinmaydi"*): **⋯ → Saqlash (Keep) → Baribir saqlash (Keep anyway)**.
2. `Dublix_..._x64-setup.exe` ni oching. **"Windows protected your PC"** (Windows Defender SmartScreen) chiqsa: **More info (Подробнее)** → **Run anyway (Выполнить в любом случае)**.
3. O'rnatuvchi administrator parolini so'ramaydi, ilova `%LOCALAPPDATA%\Dublix` ga o'rnatiladi va Start menyusida paydo bo'ladi.
4. *Kamdan-kam:* antivirus `yt-dlp.exe` ni shubhali deb o'chirsa — **Windows Security → Virus & threat protection → Protection history** → shu yozuv → **Allow on device (Разрешить на устройстве)**.

### Mac
1. `.dmg` ni oching va **Dublix** ni **Applications** papkasiga torting.
2. Applications'da Dublix'ni oching. **"Apple could not verify…"** chiqsa → **Done (Готово)**.
3. ** → System Settings → Privacy & Security** → pastga tushing → *"Dublix was blocked…"* yonida **Open Anyway (Всё равно открыть)** → parol yoki Touch ID → **Open**.
   - macOS 13–14 da: Dublix ustida **o'ng tugma → Open → Open** ham yetadi.
4. **Tezroq yo'l (yoki "damaged / повреждено" deb chiqsa):** Terminal'ni oching va yozing:
   ```
   xattr -dr com.apple.quarantine /Applications/Dublix.app
   ```

### Boshlash
1. Telegram bot **@dublix_uz_bot** — akkaunt va obuna
2. Ilovaga username va parol bilan kiring (akkaunt shu kompyuterga bog'lanadi)
3. **Sozlamalar → Modellar**: Whisper (majburiy) va kerakli modellarni yuklab oling
4. **Yangi loyiha** → video → til → ovoz → **Dublyajni boshlash**

📢 Yangiliklar: https://t.me/+ZQJXvVtell8xNTQ6

---

## 🇷🇺 Установка и предупреждения безопасности

Dublix не подписан платным сертификатом, поэтому Windows и Mac **при первом запуске** покажут предупреждение. Это нормально — пройти его нужно один раз.

**Windows:** браузер: **⋯ → Сохранить → Всё равно сохранить**. Запустите `x64-setup.exe`; при **«Система Windows защитила ваш компьютер»** → **Подробнее** → **Выполнить в любом случае**. Права администратора не нужны. Если антивирус удалил `yt-dlp.exe`: **Безопасность Windows → Защита от вирусов и угроз → Журнал защиты** → **Разрешить на устройстве**.

**Mac:** перетащите Dublix в **Программы** и откройте. При «Apple не удалось проверить…» → **Готово** → ** → Системные настройки → Конфиденциальность и безопасность** → **Всё равно открыть**. Либо в Терминале: `xattr -dr com.apple.quarantine /Applications/Dublix.app` (это же помогает при «повреждено»).

**Начало:** бот **@dublix_uz_bot** → вход в приложение → Настройки → Модели (Whisper обязателен, остальные по желанию) → Новый проект.

---

## 🇬🇧 Installation & security warnings

Dublix is not signed with a paid code-signing certificate, so Windows and macOS show a warning **the first time**. This is expected — you only do this once.

**Windows:** in the browser choose **⋯ → Keep → Keep anyway**. Run `x64-setup.exe`; on **"Windows protected your PC"** click **More info → Run anyway**. No admin rights needed. If an antivirus removes `yt-dlp.exe`: **Windows Security → Virus & threat protection → Protection history → Allow on device**.

**Mac:** drag Dublix to **Applications** and open it. On "Apple could not verify…" click **Done**, then ** → System Settings → Privacy & Security → Open Anyway**. Or in Terminal: `xattr -dr com.apple.quarantine /Applications/Dublix.app` (also fixes "is damaged").

**Get started:** **@dublix_uz_bot** → sign in → Settings → Models (Whisper is required, the rest optional) → New project.

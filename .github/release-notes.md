## 🆕 Yangi (v0.4.6)
- **O'zbekcha tez ovozlar (internetsiz).** Sozlamalar → Modellar bo'limiga yangi o'zbekcha oflayn ovozlar qo'shildi (3 ayol va 3 erkak ovozi). Kuchsiz kompyuterda ham CPU da juda tez ishlaydi, internet talab qilmaydi.
- **Ovozni eshitib ko'rish:** Sozlamalar → Modellar'da ham, loyiha ichida ham ▶ tugmasi orqali barcha 6 ta ovozni darhol sinab eshitish mumkin.
- **Ovozni o'tkazish (STS) bilan ham, usiz ham ishlaydi:** to'g'ridan-to'g'ri o'zbekcha ovoz berish yoki xohlasangiz har bir gapiruvchining asl ovoziga o'tkazish (STS) bilan birga ishlatish mumkin.

## 🆕 Yangi (v0.4.5)
- **Yangi «Ovozni o'tkazish» (STS).** Tayyor ovozni har bir gapiruvchining asl ovoziga o'tkazadigan model almashtirildi: istalgan tilda yaxshiroq ishlaydi, xatosi kam, gap uzunligi aynan saqlanadi (kesish va 50/50 buzilmaydi). Videokartada juda tez. Eskisi o'rnatilgan bo'lsa, joyi avtomatik bo'shatiladi — yangisini Sozlamalar → Modellar'dan yuklab oling.
- «Tez ovozlar (Markaziy Osiyo)» olib tashlandi. O'zbekcha uchun: Onlayn ovozlar + Ovozni o'tkazish. Shu ovozlar tanlangan eski loyihalar ochilganda ovozni qayta tanlash so'raladi.

## 🛠 Tuzatishlar (v0.4.5)
- **Uzun videoda bitta gap qayta-qayta yozilardi** (3–4-partlarda tarjima uchun hamma qatorda bir xil gap). Sabab: SRT modeli oldingi gapni keyingi bo'lakka «maslahat» qilib olib, bitta gapga tiqilib qolardi. Endi bunday bog'lanish o'chirilgan, ketma-ket 3 va undan ko'p marta aynan takrorlangan gaplar esa avtomatik olib tashlanadi.

## 🆕 Yangi (v0.4.4)
- **Qo'lda audio endi 3 xil:** 1) Bitta ovoz — hamma gap bitta faylda; 2) **Har gapiruvchiga alohida ovoz** — har biriga o'z matni va asl ovozidan namuna beriladi, har biriga alohida audio tashlaysiz; 3) Bitta ovoz + klon — ilova har bir gapiruvchining asl ovoziga o'tkazadi.
- O'zbekcha klonlovchi ovoz olib tashlandi (o'rnatilgan bo'lsa, ~2 GB joy avtomatik bo'shatiladi). O'zbekcha uchun: Onlayn yoki Tez ovozlar + Ovozni o'tkazish.
- Video kadr tezligi aniq olinadi (uzun videolarda kadr takrorlanib qolmaydi).

## 🛠 Tuzatishlar (v0.4.3)
- **Model yuklash «0 / 0 MB» da turib qolgandek ko'rinardi** (o'zbekcha klon, 23 tilli klon, ovozni o'tkazish). Endi har doim haqiqiy MB ko'rinadi; o'zbekcha klonning asosiy fayllarini ilovaning o'zi yuklaydi — uzilsa davom etadi, qotib qolmaydi.
- To'xtatib qayta «Yuklab olish» bosilsa, tayyor bo'lgan fayllar qaytadan yuklanmaydi.

## 🛠 Tuzatishlar (v0.4.2)
- **«Boshqa loyiha ishlayapti» xatosi tuzatildi.** Link orqali yuklashda ilova osilib qolishi mumkin edi (yt-dlp ogohlantirishlari to'lib qolganda). Endi bunday bo'lmaydi, «To'xtatish» yuklash paytida ham ishlaydi.
- Ilova band bo'lsa, endi **aniq nima band ekani** aytiladi (model yuklanmoqda, tezlik o'lchanmoqda yoki qaysi loyiha ishlayapti) va o'sha joyga o'tish tugmasi chiqadi.
- Jarayon kutilmaganda to'xtasa ham ilova «band» holatida qotib qolmaydi.
- Model yuklash internet «qotib» qolganda abadiy kutmaydi: 60 soniyada ma'lumot kelmasa qayta uladi, «Bekor qilish» darhol ishlaydi. Dvigatel o'rnatishda ham osilib qolish xavfi yo'qotildi.
- **Log ilovaning o'zida:** loyiha sahifasida «📄 Log» → oxirgi qatorlar, «Nusxalash» va «Faylni ochish». Jarayon boshlanmagan bo'lsa ham sababi logga yoziladi.

## 🆕 Yangi (v0.4.0) — aniqroq SRT va yangi ovozlar
- **Shovqinli videoda ham aniq SRT.** SRT olishdan oldin musiqa va shovqin olib tashlanadi, model faqat inson ovozini eshitadi. Gaplar vaqti aniqroq, partlarga kesish va 50/50 to'g'ri pauzalarga tushadi.
- **SRT modelining 3 varianti:** Yengil (~1.1 GB), O'rta (~1.7 GB), Maksimal (~3.1 GB). O'rnatilganlarning eng kuchlisi avtomatik ishlatiladi.
- **Tez ovozlar (internetsiz):** Markaziy Osiyo (o'zbek, qozoq, qirg'iz, tojik, rus va b.) va Yevropa (ingliz, ispan, fransuz, italyan, portugal, hind) tillari. Kuchsiz kompyuterda ham juda tez.
- **Har bir ovozni eshitib ko'rish:** Sozlamalar → Modellar'da til va ovozni tanlab ▶ bosing. Namuna bir marta yaratiladi va doim saqlanadi.
- Modellar bo'limida har bir model uchun sifat, vazifa, kerakli RAM va CPU/GPU tezligi ko'rsatiladi.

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

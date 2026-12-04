// server/bot.py va config.py dan avtomatik ko'chirilgan matnlar va tariflar
export default {
 "T": {
  "uz": {
   "choose_lang": "🌐 Tilni tanlang / Выберите язык:",
   "welcome": "👋 <b>Dublix</b> botiga xush kelibsiz!\n\nDublix — videolaringizni istalgan tilga dublyaj qiladigan Windows va Mac ilovasi.\n\nBu yerda akkaunt ochasiz, obuna sotib olasiz va ilovaga shu akkaunt bilan kirasiz.",
   "btn_reg": "🆕 Akkaunt ochish",
   "btn_buy": "💎 Obuna sotib olish",
   "btn_me": "👤 Mening akkauntim",
   "btn_help": "❓ Yordam",
   "btn_channel": "📢 Yangiliklar",
   "btn_lang": "🌐 Til",
   "channel_line": "📢 Yangiliklarni kanalimizda kuzatib boring:",
   "channel_btn": "📢 Kanalga o'tish",
   "menu_hint": "Menyudan kerakli bo'limni tanlang 👇",
   "have_account": "Sizda akkaunt bor: <b>{u}</b>\nIlovaga shu bilan kiring.",
   "ask_username": "Username o'ylab toping.\n<i>3–20 belgi: lotin harflari, raqam va _</i>\n\nBekor qilish: /cancel",
   "bad_username": "❌ Noto'g'ri format. Faqat lotin harflari, raqam va _ (3–20 belgi). Qayta yozing:",
   "username_taken": "❌ Bu username band. Boshqasini yozing:",
   "ask_password": "Username: <b>{u}</b> ✅\n\nEndi parol o'ylab toping (kamida 6 belgi):",
   "bad_password": "❌ Parol 6–64 belgi bo'lishi kerak. Qayta yozing:",
   "reg_fail": "❌ Akkaunt ochib bo'lmadi (username band bo'lib qolgan bo'lishi mumkin). Qaytadan urinib ko'ring.",
   "reg_ok": "✅ Akkaunt ochildi!\n\nUsername: <b>{u}</b>\nParol xavfsizlik uchun chatdan o'chirildi, uni eslab qoling.\n\nEndi <b>💎 Obuna sotib olish</b> bo'limiga o'ting.",
   "need_account": "Avval akkaunt oching: <b>🆕 Akkaunt ochish</b>",
   "choose_plan": "💎 <b>Tarifni tanlang</b>\n\n<b>Oddiy</b> — 1-rejim (avtomatik dublyaj) va 2-rejim (qo'lda tarjima/ovoz).\n<b>PRO</b> — hamma rejimlar + 3-rejim: <b>har bir gapiruvchi o'z ovozida</b>.\n\nHamma tariflarda VIP dublyaj bor.",
   "pay": "💎 <b>{plan}</b> — <b>{price}</b>\n\nQuyidagi kartaga pul o'tkazing:\n<code>{card}</code>\n{owner}\n\nTo'lovdan keyin <b>chek skrinshotini shu yerga yuboring</b> 📸\nHisobingiz 5 soat ichida faollashtiriladi.\n\nBekor qilish: /cancel",
   "send_photo": "Iltimos, chek <b>skrinshotini (rasm)</b> yuboring yoki /cancel.",
   "error_restart": "Xatolik. Qaytadan boshlang.",
   "check_received": "✅ Chek qabul qilindi.\nHisobingiz <b>5 soat ichida</b> faollashtiriladi. Natija haqida xabar beramiz.",
   "approved": "✅ To'lov tasdiqlandi!\n<b>{plan}</b> obuna <b>{until}</b> gacha faol.\nIlovaga kirib, dublyajni boshlashingiz mumkin.",
   "rejected": "❌ To'lovingiz tasdiqlanmadi (pul tushmagan).\nQayta chek yuborish uchun «💎 Obuna sotib olish» ni bosing yoki {support} ga yozing.",
   "no_account": "Sizda akkaunt yo'q. <b>🆕 Akkaunt ochish</b> ni bosing.",
   "me": "👤 Username: <b>{u}</b>\nObuna: {sub}\n💻 Kompyuter: {pc}\n\nKompyuterni almashtirsangiz, {support} ga yozing.",
   "sub_pro": "⭐ PRO, <b>{until}</b> gacha",
   "sub_basic": "✅ Oddiy, <b>{until}</b> gacha",
   "sub_none": "❌ yo'q",
   "pc_bound": "✅ bog'langan",
   "pc_free": "hali bog'lanmagan (birinchi kirgan kompyuterga bog'lanadi)",
   "help": "1️⃣ Akkaunt oching\n2️⃣ Obuna sotib oling va chek yuboring\n3️⃣ Ilovaga username va parol bilan kiring\n4️⃣ Ilova sozlamalarida Replicate kalitini ulang\n\nSavol bo'lsa: {support}",
   "cancelled": "Bekor qilindi.",
   "lang_set": "✅ Til: O'zbekcha",
   "gift": "🎁 Hisobingizga {days} kun {tier} obuna qo'shildi.\nAmal qilish: <b>{until}</b>",
   "device_reset": "🔄 Akkauntingiz kompyuterdan uzildi. Endi yangi kompyuterda kirishingiz mumkin."
  },
  "ru": {
   "choose_lang": "🌐 Tilni tanlang / Выберите язык:",
   "welcome": "👋 Добро пожаловать в <b>Dublix</b>!\n\nDublix — приложение для Windows и Mac, которое дублирует ваши видео на любой язык.\n\nЗдесь вы создаёте аккаунт, покупаете подписку и входите с ним в приложение.",
   "btn_reg": "🆕 Создать аккаунт",
   "btn_buy": "💎 Купить подписку",
   "btn_me": "👤 Мой аккаунт",
   "btn_help": "❓ Помощь",
   "btn_channel": "📢 Новости",
   "btn_lang": "🌐 Язык",
   "channel_line": "📢 Следите за новостями в нашем канале:",
   "channel_btn": "📢 Перейти в канал",
   "menu_hint": "Выберите раздел в меню 👇",
   "have_account": "У вас уже есть аккаунт: <b>{u}</b>\nВходите с ним в приложение.",
   "ask_username": "Придумайте логин.\n<i>3–20 символов: латинские буквы, цифры и _</i>\n\nОтмена: /cancel",
   "bad_username": "❌ Неверный формат. Только латинские буквы, цифры и _ (3–20 символов). Напишите ещё раз:",
   "username_taken": "❌ Этот логин занят. Напишите другой:",
   "ask_password": "Логин: <b>{u}</b> ✅\n\nТеперь придумайте пароль (минимум 6 символов):",
   "bad_password": "❌ Пароль должен быть 6–64 символа. Напишите ещё раз:",
   "reg_fail": "❌ Не удалось создать аккаунт (возможно, логин уже заняли). Попробуйте снова.",
   "reg_ok": "✅ Аккаунт создан!\n\nЛогин: <b>{u}</b>\nПароль удалён из чата ради безопасности — запомните его.\n\nТеперь откройте раздел <b>💎 Купить подписку</b>.",
   "need_account": "Сначала создайте аккаунт: <b>🆕 Создать аккаунт</b>",
   "choose_plan": "💎 <b>Выберите тариф</b>\n\n<b>Обычный</b> — режим 1 (автоматический дубляж) и режим 2 (ручной перевод/озвучка).\n<b>PRO</b> — все режимы + режим 3: <b>каждый говорящий своим голосом</b>.\n\nВо всех тарифах есть VIP-дубляж.",
   "pay": "💎 <b>{plan}</b> — <b>{price}</b>\n\nПереведите деньги на карту:\n<code>{card}</code>\n{owner}\n\nПосле оплаты <b>отправьте сюда скриншот чека</b> 📸\nАккаунт будет активирован в течение 5 часов.\n\nОтмена: /cancel",
   "send_photo": "Пожалуйста, отправьте <b>скриншот (фото)</b> чека или /cancel.",
   "error_restart": "Ошибка. Начните заново.",
   "check_received": "✅ Чек получен.\nАккаунт будет активирован <b>в течение 5 часов</b>. Мы сообщим о результате.",
   "approved": "✅ Оплата подтверждена!\nПодписка <b>{plan}</b> активна до <b>{until}</b>.\nМожете входить в приложение и начинать дубляж.",
   "rejected": "❌ Оплата не подтверждена (деньги не поступили).\nЧтобы отправить чек снова, нажмите «💎 Купить подписку» или напишите {support}.",
   "no_account": "У вас нет аккаунта. Нажмите <b>🆕 Создать аккаунт</b>.",
   "me": "👤 Логин: <b>{u}</b>\nПодписка: {sub}\n💻 Компьютер: {pc}\n\nЕсли смените компьютер, напишите {support}.",
   "sub_pro": "⭐ PRO, до <b>{until}</b>",
   "sub_basic": "✅ Обычная, до <b>{until}</b>",
   "sub_none": "❌ нет",
   "pc_bound": "✅ привязан",
   "pc_free": "ещё не привязан (привяжется к первому компьютеру, с которого войдёте)",
   "help": "1️⃣ Создайте аккаунт\n2️⃣ Купите подписку и отправьте чек\n3️⃣ Войдите в приложение с логином и паролем\n4️⃣ В настройках приложения подключите ключ Replicate\n\nВопросы: {support}",
   "cancelled": "Отменено.",
   "lang_set": "✅ Язык: Русский",
   "gift": "🎁 Вам добавлено {days} дн. подписки {tier}.\nДействует до: <b>{until}</b>",
   "device_reset": "🔄 Аккаунт отвязан от компьютера. Теперь можно войти на новом компьютере."
  }
 },
 "ADMIN_FIELDS": {
  "card_number": [
   "💳 Karta raqami",
   "Yangi karta raqamini yozing (masalan 8600 1234 5678 9012):"
  ],
  "card_owner": [
   "👤 Karta egasi",
   "Karta egasining ism-familiyasini yozing:"
  ],
  "support": [
   "📞 Aloqa (telefon yoki @username)",
   "Foydalanuvchilar bog'lanadigan telefon raqam yoki @username yozing:"
  ],
  "channel": [
   "📢 Yangiliklar kanali havolasi",
   "Kanal havolasini yozing (https://t.me/... ko'rinishida):"
  ],
  "price_week": [
   "💰 Oddiy · 1 haftalik",
   "Narxni so'mda yozing (faqat raqam, masalan 20000):"
  ],
  "price_month": [
   "💰 Oddiy · 1 oylik",
   "Narxni so'mda yozing (faqat raqam, masalan 50000):"
  ],
  "price_quarter": [
   "💰 Oddiy · 3 oylik",
   "Narxni so'mda yozing (faqat raqam, masalan 100000):"
  ],
  "price_pro_week": [
   "⭐ PRO · 1 haftalik",
   "Narxni so'mda yozing (faqat raqam, masalan 50000):"
  ],
  "price_pro_month": [
   "⭐ PRO · 1 oylik",
   "Narxni so'mda yozing (faqat raqam, masalan 200000):"
  ],
  "max_devices": [
   "💻 Kompyuterlar soni (1 akkaunt)",
   "Bitta akkaunt nechta kompyuterda ishlay olsin? Raqam yozing (masalan 1):"
  ]
 },
 "PLANS": {
  "week": {
   "days": 7,
   "price": 20000,
   "tier": "basic",
   "title": {
    "uz": "1 haftalik",
    "ru": "1 неделя"
   }
  },
  "month": {
   "days": 30,
   "price": 50000,
   "tier": "basic",
   "title": {
    "uz": "1 oylik",
    "ru": "1 месяц"
   }
  },
  "quarter": {
   "days": 90,
   "price": 100000,
   "tier": "basic",
   "title": {
    "uz": "3 oylik",
    "ru": "3 месяца"
   }
  },
  "pro_week": {
   "days": 7,
   "price": 50000,
   "tier": "pro",
   "title": {
    "uz": "PRO · 1 haftalik",
    "ru": "PRO · 1 неделя"
   }
  },
  "pro_month": {
   "days": 30,
   "price": 200000,
   "tier": "pro",
   "title": {
    "uz": "PRO · 1 oylik",
    "ru": "PRO · 1 месяц"
   }
  }
 },
 "BTN_ADMIN": "⚙️ Admin panel",
 "DEFAULTS": {
  "CARD_NUMBER": "0000 0000 0000 0000",
  "CARD_OWNER": "ISM FAMILIYA",
  "SUPPORT_CONTACT": "@admin",
  "CHANNEL_URL": "https://t.me/+ZQJXvVtell8xNTQ6",
  "MAX_DEVICES": 1
 }
};

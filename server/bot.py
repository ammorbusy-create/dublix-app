"""Telegram bot (webhook rejimi). Foydalanuvchi uchun o'zbek va rus tillari; admin panel o'zbekcha."""
import re
import time
from datetime import datetime, timedelta, timezone

import requests

import config
import db

USERNAME_RE = re.compile(r"^[A-Za-z0-9_]{3,20}$")
LANGS = ("uz", "ru")

T = {
    "uz": {
        "choose_lang": "🌐 Tilni tanlang / Выберите язык:",
        "welcome": "👋 <b>Dublix</b> botiga xush kelibsiz!\n\nDublix — videolaringizni istalgan tilga dublyaj qiladigan Windows va Mac ilovasi.\n\nBu yerda akkaunt ochasiz, obuna sotib olasiz va ilovaga shu akkaunt bilan kirasiz.",
        "btn_reg": "🆕 Akkaunt ochish", "btn_buy": "💎 Obuna sotib olish", "btn_me": "👤 Mening akkauntim",
        "btn_help": "❓ Yordam", "btn_channel": "📢 Yangiliklar", "btn_lang": "🌐 Til",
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
        "choose_plan": "💎 <b>Tarifni tanlang</b>\n\nHamma tariflarda barcha rejimlar bor.",
        "pay": "💎 <b>{plan}</b> — <b>{price}</b>\n\nQuyidagi kartaga pul o'tkazing:\n<code>{card}</code>\n{owner}\n\nTo'lovdan keyin <b>chek skrinshotini shu yerga yuboring</b> 📸\nHisobingiz 5 soat ichida faollashtiriladi.\n\nBekor qilish: /cancel",
        "send_photo": "Iltimos, chek <b>skrinshotini (rasm)</b> yuboring yoki /cancel.",
        "error_restart": "Xatolik. Qaytadan boshlang.",
        "check_received": "✅ Chek qabul qilindi.\nHisobingiz <b>5 soat ichida</b> faollashtiriladi. Natija haqida xabar beramiz.",
        "approved": "✅ To'lov tasdiqlandi!\n<b>{plan}</b> obuna <b>{until}</b> gacha faol.\nIlovaga kirib, dublyajni boshlashingiz mumkin.",
        "rejected": "❌ To'lovingiz tasdiqlanmadi (pul tushmagan).\nQayta chek yuborish uchun «💎 Obuna sotib olish» ni bosing yoki {support} ga yozing.",
        "no_account": "Sizda akkaunt yo'q. <b>🆕 Akkaunt ochish</b> ni bosing.",
        "me": "👤 Username: <b>{u}</b>\nObuna: {sub}\n💻 Kompyuter: {pc}\n\nKompyuterni almashtirsangiz, {support} ga yozing.",
        "sub_pro": "✅ Faol, <b>{until}</b> gacha", "sub_basic": "✅ Faol, <b>{until}</b> gacha", "sub_none": "❌ yo'q",
        "pc_bound": "✅ bog'langan", "pc_free": "hali bog'lanmagan (birinchi kirgan kompyuterga bog'lanadi)",
        "help": "1️⃣ Akkaunt oching\n2️⃣ Obuna sotib oling va chek yuboring\n3️⃣ Ilovaga username va parol bilan kiring\n4️⃣ Ilova sozlamalaridagi «Modellar» bo'limidan kerakli modellarni yuklab oling\n\nSavol bo'lsa: {support} yoki ilovadagi «Yordam» bo'limi",
        "cancelled": "Bekor qilindi.",
        "lang_set": "✅ Til: O'zbekcha",
        "gift": "🎁 Hisobingizga {days} kun obuna qo'shildi.\nAmal qilish: <b>{until}</b>",
        "device_reset": "🔄 Akkauntingiz kompyuterdan uzildi. Endi yangi kompyuterda kirishingiz mumkin.",
    },
    "ru": {
        "choose_lang": "🌐 Tilni tanlang / Выберите язык:",
        "welcome": "👋 Добро пожаловать в <b>Dublix</b>!\n\nDublix — приложение для Windows и Mac, которое дублирует ваши видео на любой язык.\n\nЗдесь вы создаёте аккаунт, покупаете подписку и входите с ним в приложение.",
        "btn_reg": "🆕 Создать аккаунт", "btn_buy": "💎 Купить подписку", "btn_me": "👤 Мой аккаунт",
        "btn_help": "❓ Помощь", "btn_channel": "📢 Новости", "btn_lang": "🌐 Язык",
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
        "choose_plan": "💎 <b>Выберите тариф</b>\n\nВо всех тарифах доступны все режимы.",
        "pay": "💎 <b>{plan}</b> — <b>{price}</b>\n\nПереведите деньги на карту:\n<code>{card}</code>\n{owner}\n\nПосле оплаты <b>отправьте сюда скриншот чека</b> 📸\nАккаунт будет активирован в течение 5 часов.\n\nОтмена: /cancel",
        "send_photo": "Пожалуйста, отправьте <b>скриншот (фото)</b> чека или /cancel.",
        "error_restart": "Ошибка. Начните заново.",
        "check_received": "✅ Чек получен.\nАккаунт будет активирован <b>в течение 5 часов</b>. Мы сообщим о результате.",
        "approved": "✅ Оплата подтверждена!\nПодписка <b>{plan}</b> активна до <b>{until}</b>.\nМожете входить в приложение и начинать дубляж.",
        "rejected": "❌ Оплата не подтверждена (деньги не поступили).\nЧтобы отправить чек снова, нажмите «💎 Купить подписку» или напишите {support}.",
        "no_account": "У вас нет аккаунта. Нажмите <b>🆕 Создать аккаунт</b>.",
        "me": "👤 Логин: <b>{u}</b>\nПодписка: {sub}\n💻 Компьютер: {pc}\n\nЕсли смените компьютер, напишите {support}.",
        "sub_pro": "✅ Активна до <b>{until}</b>", "sub_basic": "✅ Активна до <b>{until}</b>", "sub_none": "❌ нет",
        "pc_bound": "✅ привязан", "pc_free": "ещё не привязан (привяжется к первому компьютеру, с которого войдёте)",
        "help": "1️⃣ Создайте аккаунт\n2️⃣ Купите подписку и отправьте чек\n3️⃣ Войдите в приложение с логином и паролем\n4️⃣ В настройках приложения, в разделе «Модели», скачайте нужные модели\n\nВопросы: {support} или раздел «Поддержка» в приложении",
        "cancelled": "Отменено.",
        "lang_set": "✅ Язык: Русский",
        "gift": "🎁 Вам добавлено {days} дн. подписки.\nДействует до: <b>{until}</b>",
        "device_reset": "🔄 Аккаунт отвязан от компьютера. Теперь можно войти на новом компьютере.",
    },
}

# tugma matni -> amal (ikkala tilda ham taniladi)
ACTIONS = {}
for _l in LANGS:
    for _k in ("btn_reg", "btn_buy", "btn_me", "btn_help", "btn_channel", "btn_lang"):
        ACTIONS[T[_l][_k]] = _k
BTN_ADMIN = "⚙️ Admin panel"

# admin panelida o'zgartiriladigan sozlamalar: kalit -> (nomi, so'rov matni)
ADMIN_FIELDS = {
    "card_number": ("💳 Karta raqami", "Yangi karta raqamini yozing (masalan 8600 1234 5678 9012):"),
    "card_owner": ("👤 Karta egasi", "Karta egasining ism-familiyasini yozing:"),
    "support": ("📞 Aloqa (telefon yoki @username)", "Foydalanuvchilar bog'lanadigan telefon raqam yoki @username yozing:"),
    "channel": ("📢 Yangiliklar kanali havolasi", "Kanal havolasini yozing (https://t.me/... ko'rinishida):"),
    "price_day": ("💰 1 kunlik", "Narxni so'mda yozing (faqat raqam, masalan 10000):"),
    "price_week": ("💰 1 haftalik", "Narxni so'mda yozing (faqat raqam, masalan 20000):"),
    "price_month": ("💰 1 oylik", "Narxni so'mda yozing (faqat raqam, masalan 50000):"),
    "price_quarter": ("💰 3 oylik", "Narxni so'mda yozing (faqat raqam, masalan 100000):"),
    "max_devices": ("💻 Kompyuterlar soni (1 akkaunt)", "Bitta akkaunt nechta kompyuterda ishlay olsin? Raqam yozing (masalan 1):"),
}


_TOKEN_RE = re.compile(r"bot\d+:[A-Za-z0-9_-]+")


TRIAL_TXT = {
    "uz": {"sent": "🎁 So'rovingiz adminga yuborildi. Tasdiqlansa, 1 kunlik bepul sinov ochiladi.",
           "used": "Bepul sinov har akkauntga faqat bir marta beriladi."},
    "ru": {"sent": "🎁 Запрос отправлен администратору. После подтверждения откроется бесплатный тест на 1 день.",
           "used": "Бесплатный тест даётся только один раз на аккаунт."},
}


def _esc(s):
    """HTML parse_mode uchun foydalanuvchi matnini xavfsiz qilish."""
    return str(s).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def redact(text):
    """Bot tokeni hech qachon logga tushmasin."""
    t = str(text)
    if config.BOT_TOKEN:
        t = t.replace(config.BOT_TOKEN, "<TOKEN>")
    return _TOKEN_RE.sub("bot<TOKEN>", t)


class Telegram:
    """Tashqi so'rov (PythonAnywhere bepul tarifida proksi orqali). Proksi 503/uzilish bo'lsa — qisqa qayta urinish."""

    def call(self, method, **params):
        last = None
        for attempt in range(3):
            try:
                r = requests.post(
                    f"https://api.telegram.org/bot{config.BOT_TOKEN}/{method}", json=params, timeout=(5, 10)
                )
                return r.json()
            except (requests.exceptions.ProxyError, requests.exceptions.ConnectionError, requests.exceptions.Timeout) as e:
                last = e
                time.sleep(0.6 * (attempt + 1))
            except Exception as e:  # tarmoq xatosi botni yiqitmasin
                last = e
                break
        print("telegram xato:", method, redact(last))
        return {"ok": False}


def fmt_dt(ts):
    tz = timezone(timedelta(hours=config.TZ_OFFSET_HOURS))
    return datetime.fromtimestamp(ts, tz).strftime("%d.%m.%Y %H:%M")


def money(n, lang="uz"):
    return f"{n:,}".replace(",", " ") + (" сум" if lang == "ru" else " so'm")


def channel_url():
    return db.get_setting("channel", config.CHANNEL_URL)


def main_menu(lang, admin=False):
    t = T[lang]
    rows = [[{"text": t["btn_reg"]}, {"text": t["btn_buy"]}],
            [{"text": t["btn_me"]}, {"text": t["btn_help"]}],
            [{"text": t["btn_channel"]}, {"text": t["btn_lang"]}]]
    if admin:
        rows.append([{"text": BTN_ADMIN}])
    return {"keyboard": rows, "resize_keyboard": True}


def channel_kb(lang):
    return {"inline_keyboard": [[{"text": T[lang]["channel_btn"], "url": channel_url()}]]}


def lang_kb():
    return {"inline_keyboard": [[{"text": "🇺🇿 O'zbekcha", "callback_data": "lang:uz"},
                                 {"text": "🇷🇺 Русский", "callback_data": "lang:ru"}]]}


def plans_kb(lang):
    rows = [[{"text": f"{config.plan_title(k, lang)} — {money(db.plan_price(k), lang)}", "callback_data": f"plan:{k}"}]
            for k in config.PLANS]
    rows.append([{"text": config.TRIAL["title"].get(lang) or config.TRIAL["title"]["uz"], "callback_data": "trial"}])
    return {"inline_keyboard": rows}


def admin_text():
    lines = ["⚙️ <b>Admin panel</b>\n", "Hozirgi sozlamalar:"]
    lines.append(f"💳 Karta: <code>{db.card_number()}</code>")
    lines.append(f"👤 Egasi: {db.card_owner()}")
    lines.append(f"📞 Aloqa: {db.support_contact()}")
    lines.append(f"📢 Kanal: {channel_url()}")
    lines.append(f"💻 1 akkaunt = {db.max_devices()} ta kompyuter")
    for k in config.PLANS:
        lines.append(f"💰 {config.plan_title(k)}: {money(db.plan_price(k))}")
    u, a, inc, pend = db.stats()
    lines.append(f"\n📊 Bot obunachilari: {db.bot_users_count()} · Akkauntlar: {u}\nFaol obuna: {a}\n"
                 f"Kutilayotgan cheklar: {pend} · Tushum: {money(inc)}")
    lines.append("\nO'zgartirish uchun tugmani bosing 👇")
    return "\n".join(lines)


def admin_kb():
    rows = [[{"text": name, "callback_data": f"adm:{k}"}] for k, (name, _) in ADMIN_FIELDS.items()]
    rows.append([{"text": "📣 Xabar yuborish (hammaga)", "callback_data": "adm_bc"}])
    rows.append([{"text": "📰 Ilovaga yangilik qo'shish", "callback_data": "adm_news"}, {"text": "📋 Yangiliklar", "callback_data": "adm_news_list"}])
    rows.append([{"text": "👮 Adminlar", "callback_data": "adm_admins"}, {"text": "🧾 Kutilayotgan cheklar", "callback_data": "adm_pending"}])
    return {"inline_keyboard": rows}


class Bot:
    BC_BATCH = 20          # bitta chaqiruvda nechta xabar
    BC_BUDGET = 2.0        # soniya

    def __init__(self, tg=None):
        self.tg = tg or Telegram()
        self.buffer = None

    # ---------- yordamchi ----------
    def lang(self, tg_id):
        lang = db.get_lang(tg_id)
        return lang if lang in LANGS else "uz"

    def t(self, tg_id, key, **kw):
        return T[self.lang(tg_id)][key].format(**kw)

    def say(self, chat, text, kb=None):
        p = {"chat_id": chat, "text": text, "parse_mode": "HTML", "disable_web_page_preview": True}
        if kb == "menu":
            kb = main_menu(self.lang(chat), self.is_admin(chat))
        if kb:
            p["reply_markup"] = kb
        if self.buffer is not None:   # webhook ichida: yig'amiz (oxirgisi webhook javobi bo'lib ketadi)
            self.buffer.append(p)
            return {"ok": True}
        return self.tg.call("sendMessage", **p)

    def handle_webhook(self, update):
        """Webhook: javoblar yig'iladi. Oxirgisi Telegram so'roviga JAVOB ICHIDA qaytariladi —
        tashqi so'rov (proksi) kerak emas, shuning uchun proksi ishlamasa ham foydalanuvchi javob oladi.
        Oldingilari (bo'lsa) oddiy yo'l bilan, tartib saqlangan holda yuboriladi."""
        self.buffer = []
        try:
            self.handle(update)
        finally:
            msgs, self.buffer = self.buffer, None
        for p in msgs[:-1]:
            self.tg.call("sendMessage", **p)
        if msgs:
            return {"method": "sendMessage", **msgs[-1]}
        return None

    def is_owner(self, tg_id):
        return tg_id in config.ADMIN_IDS

    def is_admin(self, tg_id):
        return tg_id in config.ADMIN_IDS or tg_id in db.db_admins()

    def all_admins(self):
        return list(dict.fromkeys(list(config.ADMIN_IDS) + db.db_admins()))

    # ---------- kirish nuqtasi ----------
    def handle(self, update):
        if "callback_query" in update:
            return self.on_callback(update["callback_query"])
        msg = update.get("message")
        if not msg or msg.get("chat", {}).get("type") != "private":
            return
        uid = msg["from"]["id"]
        chat = msg["chat"]["id"]
        text = (msg.get("text") or "").strip()
        db.touch_bot_user(uid)

        # admin xabar tarqatish uchun xabar kutilmoqda (istalgan turdagi xabar)
        state, data = db.get_state(uid)
        if state == "bc_wait" and self.is_admin(uid) and not text.startswith("/") and text not in ACTIONS and text != BTN_ADMIN:
            return self.broadcast_preview(uid, chat, msg)

        if text.startswith("/"):
            return self.on_command(msg, uid, chat, text)
        if db.get_lang(uid) not in LANGS:
            return self.say(chat, T["uz"]["choose_lang"], lang_kb())
        if text == BTN_ADMIN and self.is_admin(uid):
            db.set_state(uid, None)
            return self.say(chat, admin_text(), admin_kb())
        if text in ACTIONS:
            db.set_state(uid, None)
            return getattr(self, "act_" + ACTIONS[text][4:])(msg, uid, chat)

        if state == "reg_username":
            return self.reg_username(msg, uid, chat, text)
        if state == "reg_password":
            return self.reg_password(msg, uid, chat, text, data)
        if state == "pay_wait_photo":
            return self.pay_photo(msg, uid, chat, data)
        if state == "admin_set" and self.is_admin(uid):
            return self.admin_set(uid, chat, data, text)
        if state == "admin_add" and self.is_owner(uid):
            return self.admin_add(uid, chat, text)
        if state == "news_wait" and self.is_admin(uid):
            return self.news_save(uid, chat, text)
        if state == "sup_reply" and self.is_admin(uid):
            return self.support_reply(uid, chat, data, text)
        self.say(chat, self.t(uid, "menu_hint"), "menu")

    # ---------- buyruqlar ----------
    def on_command(self, msg, uid, chat, text):
        cmd, *args = text.split()
        cmd = cmd.split("@")[0].lower()
        if cmd == "/start":
            db.set_state(uid, None)
            if db.get_lang(uid) not in LANGS:
                return self.say(chat, T["uz"]["choose_lang"], lang_kb())
            return self.welcome(chat)
        if cmd in ("/lang", "/til", "/язык"):
            return self.say(chat, T["uz"]["choose_lang"], lang_kb())
        if cmd == "/cancel":
            db.set_state(uid, None)
            return self.say(chat, self.t(uid, "cancelled"), "menu")
        if self.is_admin(uid):
            if cmd == "/admin":
                db.set_state(uid, None)
                return self.say(chat, admin_text(), admin_kb())
            if cmd == "/pending":
                return self.admin_pending(chat)
            if cmd == "/stats":
                return self.say(chat, admin_text())
            if cmd == "/grant" and len(args) in (2, 3) and args[1].isdigit():
                u = db.get_user_by_name(args[0])
                if not u:
                    return self.say(chat, "Bunday username topilmadi.")
                until = db.extend_subscription(u["id"], None, int(args[1]), "pro")  # bitta turdagi obuna
                self.say(u["tg_id"], self.t(u["tg_id"], "gift", days=args[1], until=fmt_dt(until)))
                return self.say(chat, f"✅ {u['username']}: obuna {fmt_dt(until)} gacha.")
            if cmd == "/reset_device" and len(args) == 1:
                u = db.get_user_by_name(args[0])
                if not u:
                    return self.say(chat, "Bunday username topilmadi.")
                db.reset_devices(u["id"])
                self.say(u["tg_id"], self.t(u["tg_id"], "device_reset"))
                return self.say(chat, f"✅ {u['username']}: kompyuter bog'lanishi tozalandi. Keyingi kirgan kompyuterga bog'lanadi.")
            if cmd in ("/ban", "/unban") and len(args) == 1:
                n = db.set_banned(args[0], cmd == "/ban")
                return self.say(chat, "Bajarildi." if n else "Bunday username topilmadi.")
            if cmd == "/user" and len(args) == 1:
                u = db.get_user_by_name(args[0])
                if not u:
                    return self.say(chat, "Topilmadi.")
                tier = db.tier_of(u)
                return self.say(
                    chat,
                    f"<b>{u['username']}</b> (tg: {u['tg_id']})\n"
                    f"Obuna: {(fmt_dt(max(u['pro_until'], u['sub_until'])) + ' gacha') if tier else 'yo‘q'}\n"
                    f"Blok: {'ha' if u['banned'] else 'yo‘q'}\nKompyuter: {db.device_count(u['id'])}/{db.max_devices()}",
                )
            if cmd == "/broadcast_status":
                return self.broadcast_status(chat)
        self.say(chat, self.t(uid, "menu_hint"), "menu")

    def welcome(self, chat):
        self.say(chat, self.t(chat, "welcome"), "menu")
        self.say(chat, self.t(chat, "channel_line"), channel_kb(self.lang(chat)))

    # ---------- menyu amallari ----------
    def act_reg(self, msg, uid, chat):
        u = db.get_user_by_tg(uid)
        if u:
            return self.say(chat, self.t(uid, "have_account", u=u["username"]), "menu")
        db.set_state(uid, "reg_username")
        self.say(chat, self.t(uid, "ask_username"))

    def act_buy(self, msg, uid, chat):
        if not db.get_user_by_tg(uid):
            return self.say(chat, self.t(uid, "need_account"), "menu")
        self.say(chat, self.t(uid, "choose_plan"), plans_kb(self.lang(uid)))

    def act_me(self, msg, uid, chat):
        u = db.get_user_by_tg(uid)
        if not u:
            return self.say(chat, self.t(uid, "no_account"), "menu")
        tier = db.tier_of(u)
        if tier == "pro":
            sub = self.t(uid, "sub_pro", until=fmt_dt(u["pro_until"]))
        elif tier == "basic":
            sub = self.t(uid, "sub_basic", until=fmt_dt(u["sub_until"]))
        else:
            sub = self.t(uid, "sub_none")
        pc = self.t(uid, "pc_bound") if db.device_count(u["id"]) else self.t(uid, "pc_free")
        self.say(chat, self.t(uid, "me", u=u["username"], sub=sub, pc=pc, support=db.support_contact()), "menu")

    def act_help(self, msg, uid, chat):
        self.say(chat, self.t(uid, "help", support=db.support_contact()), "menu")
        self.say(chat, self.t(uid, "channel_line"), channel_kb(self.lang(uid)))

    def act_channel(self, msg, uid, chat):
        self.say(chat, self.t(uid, "channel_line"), channel_kb(self.lang(uid)))

    def act_lang(self, msg, uid, chat):
        self.say(chat, T["uz"]["choose_lang"], lang_kb())

    # ---------- ro'yxatdan o'tish ----------
    def reg_username(self, msg, uid, chat, text):
        if not USERNAME_RE.match(text):
            return self.say(chat, self.t(uid, "bad_username"))
        if db.get_user_by_name(text):
            return self.say(chat, self.t(uid, "username_taken"))
        db.set_state(uid, "reg_password", text)
        self.say(chat, self.t(uid, "ask_password", u=text))

    def reg_password(self, msg, uid, chat, text, username):
        self.tg.call("deleteMessage", chat_id=chat, message_id=msg["message_id"])  # parol chatda qolmasin
        if len(text) < 6 or len(text) > 64:
            return self.say(chat, self.t(uid, "bad_password"))
        try:
            db.create_user(uid, msg["from"].get("username"), username, text)
        except Exception:
            db.set_state(uid, None)
            return self.say(chat, self.t(uid, "reg_fail"), "menu")
        db.set_state(uid, None)
        self.say(chat, self.t(uid, "reg_ok", u=username), "menu")

    # ---------- tugmalar (callback) ----------
    def on_callback(self, cb):
        uid = cb["from"]["id"]
        chat = cb["message"]["chat"]["id"]
        data = cb.get("data", "")
        self.tg.call("answerCallbackQuery", callback_query_id=cb["id"])
        db.touch_bot_user(uid)

        if data.startswith("lang:") and data[5:] in LANGS:
            db.set_lang(uid, data[5:])
            self.say(chat, self.t(uid, "lang_set"))
            return self.welcome(chat)

        if data == "trial":
            return self.trial_request(uid, chat)

        if data.startswith("plan:"):
            key = data[5:]
            user = db.get_user_by_tg(uid)
            if key not in config.PLANS or not user:
                return
            db.set_state(uid, "pay_wait_photo", key)
            lang = self.lang(uid)
            return self.say(chat, self.t(uid, "pay", plan=config.plan_title(key, lang), price=money(db.plan_price(key), lang),
                                         card=db.card_number(), owner=db.card_owner()))

        if not self.is_admin(uid):
            return

        if data.startswith("adm:"):
            key = data[4:]
            if key in ADMIN_FIELDS:
                db.set_state(uid, "admin_set", key)
                return self.say(chat, ADMIN_FIELDS[key][1] + "\n\nBekor qilish: /cancel")
            return
        if data == "adm_pending":
            return self.admin_pending(chat)
        if data == "adm_news":
            db.set_state(uid, "news_wait")
            return self.say(chat, "📰 Ilovadagi «Yangiliklar» bo'limida chiqadigan matnni yozing (2000 belgigacha).\n\nBekor qilish: /cancel")
        if data == "adm_news_list":
            return self.news_list(chat)
        if data.startswith("news_del:") and data[9:].isdigit():
            n = db.delete_news(int(data[9:]))
            self.say(chat, "🗑 Yangilik o'chirildi." if n else "Topilmadi.")
            return self.news_list(chat)
        if data.startswith("sup:") and data[4:].isdigit():
            u = db.get_user(int(data[4:]))
            if not u:
                return self.say(chat, "Foydalanuvchi topilmadi.")
            db.set_state(uid, "sup_reply", str(u["id"]))
            return self.say(chat, f"✍️ <b>{u['username']}</b> ga javobingizni yozing. U ilovadagi «Yordam» bo'limida ko'rinadi.\n\nBekor qilish: /cancel")
        if data == "adm_admins":
            return self.admins_view(uid, chat)
        if data == "adm_add" and self.is_owner(uid):
            db.set_state(uid, "admin_add")
            return self.say(chat, "Yangi adminning Telegram ID raqamini yozing.\n<i>U @userinfobot ga /start yozib, o'z ID'sini bilib oladi.</i>\n\nBekor qilish: /cancel")
        if data.startswith("adm_del:") and self.is_owner(uid):
            n = db.remove_admin(int(data[8:]))
            self.say(chat, "✅ Admin o'chirildi." if n else "Topilmadi.")
            return self.admins_view(uid, chat)
        if data == "adm_bc":
            db.set_state(uid, "bc_wait")
            return self.say(chat, f"📣 Hammaga yuboriladigan xabarni yuboring (matn, rasm, video yoki boshqa).\n"
                                  f"Hozir bot obunachilari: <b>{db.bot_users_count()}</b>\n\nBekor qilish: /cancel")
        if data.startswith("bc_go:"):
            from_chat, mid = (int(x) for x in data[6:].split(":"))
            if db.running_broadcast():
                return self.say(chat, "⏳ Oldingi tarqatish hali tugamagan. /broadcast_status")
            db.create_broadcast(uid, from_chat, mid)
            db.set_state(uid, None)
            self.say(chat, "🚀 Tarqatish boshlandi. Holatini ko'rish: /broadcast_status")
            return self.pump()
        if data == "bc_cancel":
            db.set_state(uid, None)
            return self.say(chat, "Bekor qilindi.")
        if data == "bc_more":
            self.pump()
            return self.broadcast_status(chat)

        if data.startswith(("ok:", "no:")):
            approve = data.startswith("ok:")
            res = db.decide_payment(int(data[3:]), approve, uid)
            if not res:
                return self.say(chat, "Bu to'lov allaqachon ko'rib chiqilgan.")
            p, until = res
            with db.conn() as c:
                u = c.execute("SELECT * FROM users WHERE id=?", (p["user_id"],)).fetchone()
            mark = "✅ TASDIQLANDI" if approve else "❌ RAD ETILDI"
            verdict = f"{mark}\n#{p['id']} · {u['username']} · {config.plan_title(p['plan'])} · {money(p['amount'])}"
            if p["plan"] == "trial":
                self.tg.call("editMessageText", chat_id=chat, message_id=cb["message"]["message_id"], text=verdict)
            else:
                self.tg.call("editMessageCaption", chat_id=chat, message_id=cb["message"]["message_id"], caption=verdict)
            lang = self.lang(u["tg_id"])
            if approve:
                self.say(u["tg_id"], self.t(u["tg_id"], "approved", plan=config.plan_title(p["plan"], lang), until=fmt_dt(until)), "menu")
                self.say(u["tg_id"], self.t(u["tg_id"], "channel_line"), channel_kb(lang))
            else:
                self.say(u["tg_id"], self.t(u["tg_id"], "rejected", support=db.support_contact()), "menu")

    # ---------- bepul sinov (admin tasdiqlaydi — ko'p akkaunt ochib suiiste'mol qilinmasin) ----------
    def trial_request(self, uid, chat):
        user = db.get_user_by_tg(uid)
        if not user:
            return self.say(chat, self.t(uid, "need_account"), "menu")
        tx = TRIAL_TXT[self.lang(uid)]
        if db.trial_used(user["id"]):
            return self.say(chat, tx["used"])
        pid = db.create_trial(user["id"])
        for admin in self.all_admins():
            self.trial_to_admin(admin, pid, user["username"], user["tg_username"])
        return self.say(chat, tx["sent"], "menu")

    def trial_to_admin(self, chat, pid, username, tg_username):
        self.tg.call(
            "sendMessage", chat_id=chat, parse_mode="HTML",
            text=f"🎁 Bepul sinov so'rovi #{pid}\nUser: <b>{username}</b> (@{tg_username or '-'})\n"
                 f"Tasdiqlansa — 1 kunlik obuna.\n<i>Jami akkauntlar: {db.users_count()}</i>",
            reply_markup={"inline_keyboard": [[{"text": "✅ Tasdiqlash", "callback_data": f"ok:{pid}"},
                                               {"text": "❌ Rad etish", "callback_data": f"no:{pid}"}]]},
        )

    # ---------- to'lov ----------
    def pay_photo(self, msg, uid, chat, plan_key):
        file_id = None
        if msg.get("photo"):
            file_id = msg["photo"][-1]["file_id"]
        elif msg.get("document", {}).get("mime_type", "").startswith("image/"):
            file_id = msg["document"]["file_id"]
        if not file_id:
            return self.say(chat, self.t(uid, "send_photo"))
        user = db.get_user_by_tg(uid)
        if not user or plan_key not in config.PLANS:
            db.set_state(uid, None)
            return self.say(chat, self.t(uid, "error_restart"), "menu")
        pid = db.create_payment(user["id"], plan_key, file_id)
        db.set_state(uid, None)
        self.say(chat, self.t(uid, "check_received"), "menu")
        for admin in self.all_admins():
            self.tg.call(
                "sendPhoto",
                chat_id=admin,
                photo=file_id,
                caption=f"💳 To'lov #{pid}\nUser: {user['username']} (@{user['tg_username'] or '-'})\n"
                f"Tarif: {config.plan_title(plan_key)} · {money(db.plan_price(plan_key))}",
                reply_markup={"inline_keyboard": [[{"text": "✅ Tasdiqlash", "callback_data": f"ok:{pid}"},
                                                   {"text": "❌ Rad etish", "callback_data": f"no:{pid}"}]]},
            )

    # ---------- admin ----------
    def admin_set(self, uid, chat, key, text):
        value = text.strip()
        if key == "max_devices":
            if not value.isdigit() or not (1 <= int(value) <= 10):
                return self.say(chat, "❌ 1 dan 10 gacha raqam yozing yoki /cancel:")
        elif key.startswith("price_"):
            digits = value.replace(" ", "").replace(",", "").replace(".", "")
            if not digits.isdigit() or not (1000 <= int(digits) <= 100_000_000):
                return self.say(chat, "❌ Faqat raqam yozing (masalan 50000). Qayta yozing yoki /cancel:")
            value = str(int(digits))
        elif key == "card_number":
            digits = value.replace(" ", "")
            if not digits.isdigit() or not (12 <= len(digits) <= 19):
                return self.say(chat, "❌ Karta raqami 12–19 ta raqamdan iborat bo'lishi kerak. Qayta yozing yoki /cancel:")
            value = " ".join(digits[i:i + 4] for i in range(0, len(digits), 4))
        elif key == "channel":
            if not re.match(r"^https://t\.me/\S+$", value):
                return self.say(chat, "❌ Havola https://t.me/ bilan boshlanishi kerak. Qayta yozing yoki /cancel:")
        elif not (1 <= len(value) <= 100):
            return self.say(chat, "❌ 1–100 belgi bo'lishi kerak. Qayta yozing yoki /cancel:")
        db.set_setting(key, value)
        db.set_state(uid, None)
        self.say(chat, f"✅ Saqlandi: {ADMIN_FIELDS[key][0]}", "menu")
        return self.say(chat, admin_text(), admin_kb())

    def admins_view(self, uid, chat):
        lines = ["👮 <b>Adminlar</b>\n", "Asosiy (o'rnatishda kiritilgan):"]
        lines += [f"• <code>{a}</code>" for a in config.ADMIN_IDS] or ["—"]
        extra = db.db_admins()
        lines.append("\nQo'shilganlar:")
        lines += [f"• <code>{a}</code>" for a in extra] or ["—"]
        kb = None
        if self.is_owner(uid):
            rows = [[{"text": "➕ Admin qo'shish", "callback_data": "adm_add"}]]
            rows += [[{"text": f"➖ {a} ni o'chirish", "callback_data": f"adm_del:{a}"}] for a in extra]
            kb = {"inline_keyboard": rows}
        else:
            lines.append("\n<i>Admin qo'shish/o'chirish faqat asosiy admin uchun.</i>")
        self.say(chat, "\n".join(lines), kb)

    def admin_add(self, uid, chat, text):
        v = text.strip()
        if not v.lstrip("-").isdigit():
            return self.say(chat, "❌ Faqat raqam (Telegram ID) yozing yoki /cancel:")
        db.add_admin(int(v), uid)
        db.set_state(uid, None)
        self.say(int(v), "👮 Sizga Dublix botida admin huquqi berildi. /admin", "menu")
        self.say(chat, f"✅ <code>{v}</code> admin qilindi. U botga /start yozgan bo'lishi kerak.")
        return self.admins_view(uid, chat)

    def admin_pending(self, chat):
        rows = db.pending_payments()
        if not rows:
            return self.say(chat, "Kutilayotgan to'lov yo'q ✅")
        for p in rows:
            if p["plan"] == "trial":
                self.trial_to_admin(chat, p["id"], p["username"], p["tg_username"])
                continue
            self.tg.call(
                "sendPhoto",
                chat_id=chat,
                photo=p["photo_file_id"],
                caption=f"💳 #{p['id']} · {p['username']} · {config.plan_title(p['plan'])} · {money(p['amount'])}",
                reply_markup={"inline_keyboard": [[
                    {"text": "✅ Tasdiqlash", "callback_data": f"ok:{p['id']}"},
                    {"text": "❌ Rad etish", "callback_data": f"no:{p['id']}"}]]},
            )

    # ---------- ilova yangiliklari ----------
    def news_save(self, uid, chat, text):
        if not text or len(text) > db.NEWS_MAX:
            return self.say(chat, f"❌ Matn 1–{db.NEWS_MAX} belgi bo'lishi kerak. Qayta yozing yoki /cancel:")
        nid = db.add_news(text, uid)
        db.set_state(uid, None)
        self.say(chat, f"✅ Yangilik #{nid} qo'shildi. Ilovada bir necha daqiqada ko'rinadi.", "menu")

    def news_list(self, chat):
        rows = db.list_news(10)
        if not rows:
            return self.say(chat, "Ilovada hali yangilik yo'q. «📰 Ilovaga yangilik qo'shish» tugmasini bosing.")
        for r in rows:
            short = r["text"] if len(r["text"]) <= 300 else r["text"][:300] + "…"
            self.say(chat, f"📰 #{r['id']} · {fmt_dt(r['created_at'])}\n\n{_esc(short)}",
                     {"inline_keyboard": [[{"text": "🗑 O'chirish", "callback_data": f"news_del:{r['id']}"}]]})

    # ---------- support ----------
    def support_to_admins(self, user, mid, text):
        """Ilovadan kelgan xabar: hamma adminlarga, «Javob berish» tugmasi bilan."""
        body = (f"🆘 <b>Yordam so'rovi</b> #{mid}\nUser: <b>{_esc(user['username'])}</b> (@{_esc(user['tg_username'] or '-')})\n\n"
                f"{_esc(text)}")
        kb = {"inline_keyboard": [[{"text": "✍️ Javob berish", "callback_data": f"sup:{user['id']}"}]]}
        for admin in self.all_admins():
            self.tg.call("sendMessage", chat_id=admin, text=body, parse_mode="HTML", reply_markup=kb)

    def support_reply(self, uid, chat, user_id, text):
        u = db.get_user(int(user_id)) if str(user_id).isdigit() else None
        if not u:
            db.set_state(uid, None)
            return self.say(chat, "Foydalanuvchi topilmadi.", "menu")
        if not text or len(text) > db.SUPPORT_MAX:
            return self.say(chat, f"❌ Javob 1–{db.SUPPORT_MAX} belgi bo'lishi kerak. Qayta yozing yoki /cancel:")
        db.add_support(u["id"], "admin", text, uid)
        db.set_state(uid, None)
        # foydalanuvchiga botda ham xabar (ilovani ochmagan bo'lsa ham bilsin)
        lang = self.lang(u["tg_id"])
        head = "💬 Поддержка Dublix ответила:" if lang == "ru" else "💬 Dublix yordam xizmati javob berdi:"
        self.say(u["tg_id"], f"{head}\n\n{_esc(text)}")
        self.say(chat, f"✅ Javob <b>{_esc(u['username'])}</b> ga yuborildi.", "menu")

    # ---------- xabar tarqatish ----------
    def broadcast_preview(self, uid, chat, msg):
        db.set_state(uid, "bc_confirm")
        self.say(chat, "👇 Xabar shunday ko'rinadi:")
        self.tg.call("copyMessage", chat_id=chat, from_chat_id=chat, message_id=msg["message_id"])
        n = db.bot_users_count()
        self.say(chat, f"Shu xabar <b>{n}</b> kishiga yuborilsinmi?", {"inline_keyboard": [[
            {"text": f"✅ Yuborish ({n})", "callback_data": f"bc_go:{chat}:{msg['message_id']}"},
            {"text": "❌ Bekor qilish", "callback_data": "bc_cancel"}]]})

    def pump(self):
        """Navbatdagi tarqatishdan bir qismini yuboradi (har bir so'rovda ozgina — webhook kechikmasin)."""
        b = db.running_broadcast()
        if not b:
            return
        started = time.monotonic()
        ids = db.broadcast_take(b["id"], self.BC_BATCH)
        sent = failed = 0
        last = b["cursor"]
        for tg_id in ids:
            if time.monotonic() - started > self.BC_BUDGET:
                break
            r = self.tg.call("copyMessage", chat_id=tg_id, from_chat_id=b["from_chat"], message_id=b["message_id"])
            if r.get("ok"):
                sent += 1
            elif r.get("error_code") == 429:  # Telegram cheklovi — keyingi safar davom etamiz
                break
            else:
                failed += 1
                if r.get("error_code") in (400, 403):
                    db.mark_blocked(tg_id)
            last = tg_id
            time.sleep(0.04)
        done = len(ids) < self.BC_BATCH and last == (ids[-1] if ids else last)
        b2 = db.broadcast_progress(b["id"], last, sent, failed, done)
        if done:
            self.say(b2["admin_id"], f"✅ Tarqatish tugadi.\nYuborildi: <b>{b2['sent']}</b> · Yetmadi: {b2['failed']}")

    def broadcast_status(self, chat):
        b = db.running_broadcast()
        if not b:
            return self.say(chat, "Hozir faol tarqatish yo'q.")
        self.say(chat, f"⏳ Tarqatish davom etmoqda.\nYuborildi: <b>{b['sent']}</b> · Yetmadi: {b['failed']}\n"
                       f"Jami obunachilar: {db.bot_users_count()}",
                 {"inline_keyboard": [[{"text": "▶️ Tezlashtirish", "callback_data": "bc_more"}]]})

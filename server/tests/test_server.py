import os
import sys
import tempfile

import pytest

sys.path.insert(0, os.path.dirname(os.path.dirname(__file__)))
os.environ["DB_PATH"] = tempfile.mktemp(suffix=".db")
os.environ["ADMIN_IDS"] = "999"
os.environ["WEBHOOK_SECRET"] = "testsecret"

import config  # noqa: E402
import db  # noqa: E402
import app as appmod  # noqa: E402
from bot import Bot  # noqa: E402


class FakeTG:
    def __init__(self):
        self.calls = []

    def call(self, method, **p):
        self.calls.append((method, p))
        return {"ok": True}

    def texts(self, chat):
        return [p.get("text") or p.get("caption") for m, p in self.calls if p.get("chat_id") == chat]


@pytest.fixture()
def env():
    db.init()
    with db.conn() as c:
        for t in ("users", "sessions", "payments", "tg_state", "login_attempts", "bot_users", "admins",
                  "broadcasts", "devices", "settings", "news", "support_msgs"):
            c.execute(f"DELETE FROM {t}")
    tg = FakeTG()
    appmod.bot = Bot(tg)
    return appmod.app.test_client(), tg


def msg(uid, text=None, **kw):
    m = {"message_id": 1, "from": {"id": uid, "username": f"tg{uid}"}, "chat": {"id": uid, "type": "private"}}
    if text is not None:
        m["text"] = text
    m.update(kw)
    return {"message": m}


def send(client, update):
    r = client.post("/tg/testsecret", json=update, headers={"X-Telegram-Bot-Api-Secret-Token": "testsecret"})
    assert r.status_code == 200
    # webhook javobi ichidagi xabar ham "yuborilgan" deb hisoblanadi
    if r.is_json and r.get_json() and r.get_json().get("method") == "sendMessage":
        j = dict(r.get_json())
        appmod.bot.tg.calls.append((j.pop("method"), j))


def register(client, uid, name, pw):
    if not db.get_lang(uid):
        db.set_lang(uid, "uz")
    send(client, msg(uid, "🆕 Akkaunt ochish"))
    send(client, msg(uid, name))
    send(client, msg(uid, pw))


def test_full_flow(env):
    client, tg = env
    register(client, 1, "ali_01", "secret12")
    assert db.get_user_by_name("ali_01")
    assert any(m == "deleteMessage" for m, _ in tg.calls)             # parol chatdan o'chirildi

    # obunasiz: ruxsat yo'q
    r = client.post("/api/login", json={"username": "ALI_01", "password": "secret12", "device_id": "pc1-aaaaaaaaaaaaaaaaaaaa"})
    tok = r.get_json()["token"]
    h = {"Authorization": f"Bearer {tok}", "X-Device-Id": "pc1-aaaaaaaaaaaaaaaaaaaa"}
    assert client.post("/api/check", headers=h).get_json()["allowed"] is False

    # to'lov
    send(client, {"callback_query": {"id": "c", "from": {"id": 1}, "data": "plan:month",
                                     "message": {"message_id": 5, "chat": {"id": 1}}}})
    assert any("5 soat" in (t or "") for t in tg.texts(1))
    send(client, msg(1, photo=[{"file_id": "F1"}]))
    assert any(m == "sendPhoto" and p["chat_id"] == 999 for m, p in tg.calls)  # adminga ketdi
    pid = db.pending_payments()[0]["id"]

    # begona odam tasdiqlay olmaydi
    send(client, {"callback_query": {"id": "c", "from": {"id": 5}, "data": f"ok:{pid}",
                                     "message": {"message_id": 6, "chat": {"id": 5}}}})
    assert db.get_payment(pid)["status"] == "pending"

    # admin tasdiqlaydi
    cb = {"callback_query": {"id": "c", "from": {"id": 999}, "data": f"ok:{pid}",
                             "message": {"message_id": 7, "chat": {"id": 999}}}}
    send(client, cb)
    send(client, cb)                                                   # ikkinchi bosish ta'sir qilmaydi
    j = client.post("/api/check", headers=h).get_json()
    assert j["allowed"] is True
    assert abs(j["expires_at"] - (db.now() + 30 * 86400)) < 5          # aynan 30 kun, ikki marta emas


def test_extend_stacks(env):
    client, _ = env
    register(client, 1, "bob", "secret12")
    u = db.get_user_by_name("bob")
    a = db.extend_subscription(u["id"], "week")
    b = db.extend_subscription(u["id"], "week")
    assert b - a == 7 * 86400


def test_reject_and_bad_inputs(env):
    client, tg = env
    register(client, 1, "ali", "secret12")
    db.set_lang(2, "uz")
    send(client, msg(2, "🆕 Akkaunt ochish"))
    send(client, msg(2, "ali"))                                        # band
    assert db.get_state(2)[0] == "reg_username"
    send(client, msg(2, "a b"))                                        # noto'g'ri format
    assert db.get_state(2)[0] == "reg_username"
    send(client, msg(2, "newuser"))
    send(client, msg(2, "123"))                                        # qisqa parol
    assert db.get_user_by_tg(2) is None
    # rad etish
    send(client, {"callback_query": {"id": "c", "from": {"id": 1}, "data": "plan:week",
                                     "message": {"message_id": 5, "chat": {"id": 1}}}})
    send(client, msg(1, photo=[{"file_id": "F"}]))
    pid = db.pending_payments()[0]["id"]
    send(client, {"callback_query": {"id": "c", "from": {"id": 999}, "data": f"no:{pid}",
                                     "message": {"message_id": 7, "chat": {"id": 999}}}})
    assert db.get_payment(pid)["status"] == "rejected"
    assert db.get_user_by_name("ali")["sub_until"] == 0


def test_login_security(env):
    client, _ = env
    register(client, 1, "ali", "secret12")
    for _ in range(8):
        assert client.post("/api/login", json={"username": "ali", "password": "x", "device_id": "d-aaaaaaaaaaaaaaaaaaaa"}).status_code == 401
    r = client.post("/api/login", json={"username": "ali", "password": "secret12", "device_id": "d-aaaaaaaaaaaaaaaaaaaa"})
    assert r.status_code == 429                                        # to'g'ri parol ham bloklangan
    assert client.post("/api/check").status_code == 401
    assert client.post("/tg/wrong", json={}).status_code == 404
    assert client.post("/tg/testsecret", json={}).status_code == 403   # header yo'q


def test_account_bound_to_first_computer(env):
    client, tg = env
    with db.conn() as c:
        c.execute("DELETE FROM settings")
        c.execute("DELETE FROM devices")
    register(client, 1, "ali", "secret12")
    login = lambda dev, pw="secret12": client.post("/api/login", json={"username": "ali", "password": pw, "device_id": dev})
    A, B = "pc-A-" + "a" * 20, "pc-B-" + "b" * 20
    assert login("short").status_code == 426                      # eski/soxta ilova
    r = login(A)
    assert r.status_code == 200
    tok = r.get_json()["token"]
    assert login(A).status_code == 200                            # o'sha kompyuter qayta kira oladi
    r = login(B)
    assert r.status_code == 403 and r.get_json()["error"] == "device_limit"   # boshqa kompyuter — yo'q
    assert any("boshqa kompyuterdan" in (t or "") for t in tg.texts(999))      # adminga xabar
    # token boshqa kompyuterga ko'chirilsa ham ishlamaydi
    ok = lambda t, d: client.post("/api/check", headers={"Authorization": f"Bearer {t}", "X-Device-Id": d}).status_code
    tok = login(A).get_json()["token"]
    assert ok(tok, A) == 200
    assert ok(tok, B) == 401
    assert ok(tok, "") == 401
    # admin kompyuterni tozalaydi -> yangi kompyuter bog'lanadi, eskisi chiqib ketadi
    send(client, msg(999, "/reset_device ali"))
    assert ok(tok, A) == 401
    tokB = login(B).get_json()["token"]
    assert ok(tokB, B) == 200
    assert login(A).status_code == 403
    # limitni 2 ga oshirish
    db.set_setting("max_devices", "2")
    assert login(A).status_code == 200
    assert login("pc-C-" + "c" * 20).status_code == 403
    # blok
    db.set_banned("ali", True)
    assert ok(tokB, B) == 403


def test_concurrent_approve_only_once(env):
    import threading
    client, tg = env
    register(client, 1, "ali", "secret12")
    u = db.get_user_by_name("ali")
    pid = db.create_payment(u["id"], "week", "F")
    res = []
    ths = [threading.Thread(target=lambda: res.append(db.decide_payment(pid, True, 999))) for _ in range(8)]
    [t.start() for t in ths]
    [t.join() for t in ths]
    assert sum(1 for r in res if r) == 1
    assert abs(db.get_user_by_name("ali")["sub_until"] - (db.now() + 7 * 86400)) < 5


def test_admin_panel_changes_card_and_prices(env):
    client, tg = env
    db.init()
    with db.conn() as c:
        c.execute("DELETE FROM settings")
    cb = lambda uid, data: {"callback_query": {"id": "c", "from": {"id": uid}, "data": data,
                                                "message": {"message_id": 9, "chat": {"id": uid}}}}
    # admin menyusida tugma bor, oddiy userda yo'q
    db.set_lang(999, "uz")
    db.set_lang(1, "uz")
    send(client, msg(999, "/start"))
    send(client, msg(1, "/start"))
    kb = lambda chat: [p.get("reply_markup") for m, p in tg.calls if p.get("chat_id") == chat and "keyboard" in (p.get("reply_markup") or {})][-1]
    assert any(b["text"] == "⚙️ Admin panel" for row in kb(999)["keyboard"] for b in row)
    assert not any(b["text"] == "⚙️ Admin panel" for row in kb(1)["keyboard"] for b in row)

    # begona odam o'zgartira olmaydi
    send(client, cb(1, "adm:price_month"))
    send(client, msg(1, "1000"))
    assert db.plan_price("month") == 50_000

    # admin: noto'g'ri qiymat rad etiladi, keyin to'g'risi saqlanadi
    send(client, msg(999, "⚙️ Admin panel"))
    send(client, cb(999, "adm:price_month"))
    send(client, msg(999, "ellik ming"))
    assert db.plan_price("month") == 50_000
    send(client, msg(999, "65 000"))
    assert db.plan_price("month") == 65_000
    send(client, cb(999, "adm:card_number"))
    send(client, msg(999, "9860123412341234"))
    assert db.card_number() == "9860 1234 1234 1234"
    send(client, cb(999, "adm:support"))
    send(client, msg(999, "+998 90 123 45 67"))
    assert db.support_contact() == "+998 90 123 45 67"

    # foydalanuvchi yangi narx va kartani ko'radi, to'lov yangi narxda yoziladi
    register(client, 1, "vali", "secret12")
    send(client, msg(1, "💎 Obuna sotib olish"))
    plans = [p["reply_markup"] for m, p in tg.calls if p.get("chat_id") == 1 and "inline_keyboard" in (p.get("reply_markup") or {})][-1]
    assert any("65 000 so'm" in b["text"] for row in plans["inline_keyboard"] for b in row)
    send(client, cb(1, "plan:month"))
    assert any("9860 1234 1234 1234" in (t or "") and "65 000" in (t or "") for t in tg.texts(1))
    send(client, msg(1, photo=[{"file_id": "F"}]))
    assert db.pending_payments()[0]["amount"] == 65_000



def cbq(uid, data):
    return {"callback_query": {"id": "c", "from": {"id": uid}, "data": data,
                               "message": {"message_id": 9, "chat": {"id": uid}}}}


def test_language_choice_and_russian_flow(env):
    client, tg = env
    send(client, msg(5, "/start"))
    assert any("Tilni tanlang" in (t or "") for t in tg.texts(5))          # avval til so'raladi
    send(client, cbq(5, "lang:ru"))
    assert db.get_lang(5) == "ru"
    assert any("Добро пожаловать" in (t or "") for t in tg.texts(5))
    # kanal havolasi tugmada
    assert any((p.get("reply_markup") or {}).get("inline_keyboard", [[{}]])[0][0].get("url", "").startswith("https://t.me/")
               for m, p in tg.calls if p.get("chat_id") == 5)
    send(client, msg(5, "🆕 Создать аккаунт"))
    send(client, msg(5, "ivan_1"))
    send(client, msg(5, "parol123"))
    assert db.get_user_by_name("ivan_1")
    assert any("Аккаунт создан" in (t or "") for t in tg.texts(5))
    # o'zbekcha tugma ham ishlaydi, javob esa foydalanuvchi tilida
    send(client, msg(5, "👤 Mening akkauntim"))
    assert "Логин" in tg.texts(5)[-1]


def test_every_plan_opens_all_modes(env):
    client, tg = env
    register(client, 1, "ali", "secret12")
    dev = "pc-A-" + "a" * 20
    tok = client.post("/api/login", json={"username": "ali", "password": "secret12", "device_id": dev}).get_json()["token"]
    h = {"Authorization": f"Bearer {tok}", "X-Device-Id": dev}
    send(client, cbq(1, "plan:day"))
    assert any("10 000" in (t or "") for t in tg.texts(1))
    send(client, msg(1, photo=[{"file_id": "F"}]))
    p = db.pending_payments()[0]
    assert p["amount"] == 10_000
    send(client, cbq(999, f"ok:{p['id']}"))
    j = client.post("/api/check", headers=h).get_json()
    assert j["allowed"] is True and j["tier"] == "pro"
    assert abs(j["pro_expires_at"] - (db.now() + 86400)) < 5
    db.extend_subscription(db.get_user_by_name("ali")["id"], "week")
    j2 = client.post("/api/check", headers=h).get_json()
    assert j2["tier"] == "pro" and j2["pro_expires_at"] == j["pro_expires_at"] + 7 * 86400


def test_free_trial_once_with_admin_approval(env):
    client, tg = env
    register(client, 1, "ali", "secret12")
    send(client, cbq(1, "trial"))
    p = db.pending_payments()[0]
    assert p["plan"] == "trial" and p["amount"] == 0
    assert any("Bepul sinov so'rovi" in (t or "") for t in tg.texts(999))
    send(client, cbq(1, "trial"))                       # ikkinchi marta — rad
    assert len(db.pending_payments()) == 1
    send(client, cbq(999, f"ok:{p['id']}"))
    u = db.get_user_by_name("ali")
    assert db.tier_of(u) == "pro" and abs(u["pro_until"] - (db.now() + 86400)) < 5
    send(client, cbq(1, "trial"))                       # tasdiqlangandan keyin ham — rad
    assert len(db.pending_payments()) == 0


def test_admins_add_and_remove(env):
    client, tg = env
    db.set_lang(999, "uz")
    db.set_lang(77, "uz")
    send(client, msg(77, "/admin"))                                # hali admin emas
    assert not any("Admin panel" in (t or "") for t in tg.texts(77))
    send(client, cbq(999, "adm_add"))
    send(client, msg(999, "77"))
    assert 77 in db.db_admins()
    send(client, msg(77, "/admin"))
    assert any("Admin panel" in (t or "") for t in tg.texts(77))
    # qo'shilgan admin boshqa admin qo'sha olmaydi
    send(client, cbq(77, "adm_add"))
    send(client, msg(77, "88"))
    assert 88 not in db.db_admins()
    send(client, cbq(999, "adm_del:77"))
    assert 77 not in db.db_admins()


def test_broadcast(env):
    client, tg = env
    for u in range(100, 145):
        db.touch_bot_user(u)
    db.set_lang(999, "uz")
    send(client, cbq(999, "adm_bc"))
    send(client, {"message": {"message_id": 555, "from": {"id": 999}, "chat": {"id": 999, "type": "private"},
                              "photo": [{"file_id": "PIC"}], "caption": "Aksiya!"}})
    assert db.get_state(999)[0] == "bc_confirm"
    send(client, cbq(999, "bc_go:999:555"))
    for _ in range(10):                                            # keyingi so'rovlar navbatni davom ettiradi
        client.get("/api/ping")
        send(client, msg(100, "/start"))
    copies = [p for m, p in tg.calls if m == "copyMessage" and p.get("message_id") == 555 and p["chat_id"] != 999]
    targets = {p["chat_id"] for p in copies}
    assert set(range(100, 145)) <= targets
    assert len(copies) == len(targets)                             # hech kimga ikki marta emas
    assert db.running_broadcast() is None
    assert any("Tarqatish tugadi" in (t or "") for t in tg.texts(999))



def test_webhook_reply_and_proxy_failure(env):
    """Proksi ishlamasa ham (tashqi so'rov xato) foydalanuvchi oxirgi javobni webhook javobi orqali oladi."""
    client, tg = env

    class DeadTG(FakeTG):
        def call(self, method, **p):
            self.calls.append((method, p))
            return {"ok": False}

    appmod.bot.tg = DeadTG()
    db.set_lang(42, "uz")
    r = client.post("/tg/testsecret", json=msg(42, "❓ Yordam"), headers={"X-Telegram-Bot-Api-Secret-Token": "testsecret"})
    j = r.get_json()
    assert j["method"] == "sendMessage" and j["chat_id"] == 42
    assert "t.me" in str(j["reply_markup"])          # oxirgi xabar: kanal tugmasi
    # birinchi xabar (yordam matni) tashqi yo'l bilan urinildi
    assert any(m == "sendMessage" and "Akkaunt oching" in p["text"] for m, p in appmod.bot.tg.calls)


def test_token_is_redacted():
    import bot as b
    old = b.config.BOT_TOKEN
    b.config.BOT_TOKEN = "123456:ABC-def_ghi"
    try:
        s = b.redact("url /bot123456:ABC-def_ghi/sendMessage va bot999:XYZ_1-2/getMe")
        assert "ABC-def" not in s and "XYZ_1" not in s and "<TOKEN>" in s
    finally:
        b.config.BOT_TOKEN = old


def test_relay_ip_only_with_key(env, monkeypatch):
    import app as app_module
    monkeypatch.setattr(config, "RELAY_KEY", "k" * 20)
    with app_module.app.test_request_context(headers={"X-Relay-Key": "k" * 20, "X-Client-IP": "1.2.3.4", "X-Real-IP": "9.9.9.9"}):
        assert app_module._client_key() == "r:1.2.3.4"
    with app_module.app.test_request_context(headers={"X-Relay-Key": "bad", "X-Client-IP": "1.2.3.4", "X-Real-IP": "9.9.9.9"}):
        assert app_module._client_key() == "9.9.9.9"


def _login(client, uid, name):
    register(client, uid, name, "secret12")
    r = client.post("/api/login", json={"username": name, "password": "secret12", "device_id": f"pc-{uid}-aaaaaaaaaaaaaaaa"})
    tok = r.get_json()["token"]
    return {"Authorization": f"Bearer {tok}", "X-Device-Id": f"pc-{uid}-aaaaaaaaaaaaaaaa"}


def test_plans_follow_admin_prices(env):
    client, tg = env
    db.set_lang(999, "uz")
    j = client.get("/api/plans").get_json()
    by = {p["id"]: p for p in j["plans"]}
    assert by["day"]["price"] == config.PLANS["day"]["price"] and j["bot_url"].startswith("https://t.me/")
    # admin botda narxni o'zgartiradi -> ilova API'si darhol yangi narxni beradi
    send(client, {"callback_query": {"id": "c", "from": {"id": 999}, "message": {"chat": {"id": 999}, "message_id": 5}, "data": "adm:price_day"}})
    send(client, msg(999, "12 500"))
    by = {p["id"]: p for p in client.get("/api/plans").get_json()["plans"]}
    assert by["day"]["price"] == 12500


def test_news_from_admin_panel(env):
    client, tg = env
    db.set_lang(999, "uz")
    assert client.get("/api/news").get_json()["news"] == []
    send(client, {"callback_query": {"id": "c", "from": {"id": 999}, "message": {"chat": {"id": 999}, "message_id": 5}, "data": "adm_news"}})
    send(client, msg(999, "Yangi versiya 0.3.0 chiqdi!"))
    n = client.get("/api/news").get_json()["news"]
    assert len(n) == 1 and n[0]["text"] == "Yangi versiya 0.3.0 chiqdi!"
    # oddiy foydalanuvchi yangilik qo'sha olmaydi
    db.set_lang(5, "uz")
    send(client, {"callback_query": {"id": "c", "from": {"id": 5}, "message": {"chat": {"id": 5}, "message_id": 5}, "data": "adm_news"}})
    send(client, msg(5, "spam"))
    assert len(client.get("/api/news").get_json()["news"]) == 1
    # o'chirish
    send(client, {"callback_query": {"id": "c", "from": {"id": 999}, "message": {"chat": {"id": 999}, "message_id": 5}, "data": f"news_del:{n[0]['id']}"}})
    assert client.get("/api/news").get_json()["news"] == []


def test_support_round_trip(env):
    client, tg = env
    db.set_lang(999, "uz")
    h = _login(client, 7, "vali_07")
    assert client.get("/api/support").status_code == 401                       # tokensiz
    assert client.post("/api/support", json={"text": "  "}, headers=h).status_code == 400
    r = client.post("/api/support", json={"text": "Dublyaj <to'xtab> qoldi"}, headers=h)
    assert r.get_json()["ok"]
    # adminga «Javob berish» tugmasi bilan keldi (HTML xavfsiz)
    sent = [p for m, p in tg.calls if p.get("chat_id") == 999 and "Yordam so'rovi" in (p.get("text") or "")]
    assert sent and "&lt;to'xtab&gt;" in sent[0]["text"]
    cb = sent[0]["reply_markup"]["inline_keyboard"][0][0]["callback_data"]
    send(client, {"callback_query": {"id": "c", "from": {"id": 999}, "message": {"chat": {"id": 999}, "message_id": 5}, "data": cb}})
    send(client, msg(999, "Ilovani qayta ishga tushiring"))
    th = client.get("/api/support", headers=h).get_json()["messages"]
    assert [m["sender"] for m in th] == ["user", "admin"] and th[1]["text"] == "Ilovani qayta ishga tushiring"
    assert any("Ilovani qayta ishga tushiring" in (x or "") for x in tg.texts(7))   # botda ham xabar
    # boshqa foydalanuvchi bu suhbatni ko'rmaydi
    h2 = _login(client, 8, "gani_08")
    assert client.get("/api/support", headers=h2).get_json()["messages"] == []


def test_support_rate_limit(env):
    client, tg = env
    h = _login(client, 9, "spam_09")
    for _ in range(20):
        assert client.post("/api/support", json={"text": "x"}, headers=h).status_code == 200
    assert client.post("/api/support", json={"text": "x"}, headers=h).status_code == 429


def test_daily_cleanup(env):
    client, tg = env
    h = _login(client, 11, "old_11")
    with db.conn() as c:
        c.execute("UPDATE sessions SET last_seen=?", (db.now() - 100 * 86400,))
    assert db.daily_cleanup(force=True)
    assert client.post("/api/check", headers=h).status_code == 401              # eski sessiya o'chdi
    assert db.daily_cleanup() is False                                         # kuniga faqat bir marta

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
        for t in ("users", "sessions", "payments", "tg_state", "login_attempts"):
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


def register(client, uid, name, pw):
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
    send(client, msg(999, "/start"))
    send(client, msg(1, "/start"))
    kb = lambda chat: [p.get("reply_markup") for m, p in tg.calls if p.get("chat_id") == chat and p.get("reply_markup")][-1]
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

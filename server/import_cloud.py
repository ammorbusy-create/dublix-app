"""Cloudflare (D1) dagi ma'lumotlarni shu bazaga qo'shadi. Bir marta ishlatiladi:  python3 import_cloud.py cloud_export.json
Foydalanuvchilar Telegram ID bo'yicha birlashtiriladi; obuna muddatlari kattarog'i olinadi. Qayta ishga tushirish xavfsiz."""
import json
import sys

import db

data = json.load(open(sys.argv[1] if len(sys.argv) > 1 else "cloud_export.json"))
db.init()
ids = {}
with db.conn() as c:
    c.execute("BEGIN IMMEDIATE")
    for u in data.get("users", []):
        row = c.execute("SELECT * FROM users WHERE tg_id=?", (u["tg_id"],)).fetchone()
        if row:
            c.execute("UPDATE users SET pw_hash=?, tg_username=?, sub_until=?, pro_until=?, plan=COALESCE(?, plan), banned=? WHERE id=?",
                      (u["pw_hash"], u["tg_username"], max(row["sub_until"], u["sub_until"]), max(row["pro_until"], u["pro_until"]),
                       u["plan"], u["banned"], row["id"]))
            ids[u["id"]] = row["id"]
        else:
            name = u["username"]
            if c.execute("SELECT 1 FROM users WHERE username=?", (name,)).fetchone():
                name = f"{name}_{u['tg_id'] % 10000}"
            cur = c.execute("INSERT INTO users(tg_id,tg_username,username,pw_hash,created_at,sub_until,pro_until,plan,banned) VALUES(?,?,?,?,?,?,?,?,?)",
                            (u["tg_id"], u["tg_username"], name, u["pw_hash"], u["created_at"], u["sub_until"], u["pro_until"], u["plan"], u["banned"]))
            ids[u["id"]] = cur.lastrowid
    for s in data.get("sessions", []):
        if s["user_id"] in ids:
            c.execute("INSERT OR IGNORE INTO sessions(token_hash,user_id,device_id,created_at,last_seen) VALUES(?,?,?,?,?)",
                      (s["token_hash"], ids[s["user_id"]], s["device_id"], s["created_at"], s["last_seen"]))
    for d in data.get("devices", []):
        if d["user_id"] in ids:
            c.execute("INSERT OR IGNORE INTO devices(user_id,device_id,first_seen,last_seen) VALUES(?,?,?,?)",
                      (ids[d["user_id"]], d["device_id"], d["first_seen"], d["last_seen"]))
    for p in data.get("payments", []):
        uid = ids.get(p["user_id"])
        if uid and not c.execute("SELECT 1 FROM payments WHERE user_id=? AND created_at=? AND plan=?", (uid, p["created_at"], p["plan"])).fetchone():
            c.execute("INSERT INTO payments(user_id,plan,amount,status,photo_file_id,created_at,decided_at,decided_by) VALUES(?,?,?,?,?,?,?,?)",
                      (uid, p["plan"], p["amount"], p["status"], p["photo_file_id"], p["created_at"], p["decided_at"], p["decided_by"]))
    for b in data.get("bot_users", []):
        c.execute("INSERT OR IGNORE INTO bot_users(tg_id,lang,first_seen,blocked) VALUES(?,?,?,?)",
                  (b["tg_id"], b["lang"], b["first_seen"], b["blocked"]))
    for a in data.get("admins", []):
        c.execute("INSERT OR IGNORE INTO admins(tg_id,added_by,added_at) VALUES(?,?,?)", (a["tg_id"], a["added_by"], a["added_at"]))
print(f"Ko'chirildi: {len(ids)} akkaunt, {len(data.get('payments', []))} to'lov, {len(data.get('bot_users', []))} bot obunachisi")

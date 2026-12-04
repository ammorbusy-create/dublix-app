// Dublix server — Cloudflare Worker + D1. server/ (Flask) dagi bot va API ning aynan o'zi.
import DATA from "./data.js";

const { T, ADMIN_FIELDS, PLANS, BTN_ADMIN, DEFAULTS } = DATA;
const LANGS = ["uz", "ru"];
const USERNAME_RE = /^[A-Za-z0-9_]{3,20}$/;
const PBKDF2_ITER = 20000; // Workers bepul tarifida CPU chegarasi uchun
const ACTIONS = {};
for (const l of LANGS) for (const k of ["btn_reg", "btn_buy", "btn_me", "btn_help", "btn_channel", "btn_lang"]) ACTIONS[T[l][k]] = k;

const now = () => Math.floor(Date.now() / 1000);
const enc = new TextEncoder();
const b64 = (buf) => btoa(String.fromCharCode(...new Uint8Array(buf)));
const b64url = (buf) => b64(buf).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const hex = (buf) => [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
const sha256 = async (s) => hex(await crypto.subtle.digest("SHA-256", enc.encode(s)));
const json = (obj, status = 200) => new Response(JSON.stringify(obj), { status, headers: { "content-type": "application/json" } });

function safeEq(a, b) {
  a = String(a); b = String(b);
  if (a.length !== b.length) return false;
  let r = 0;
  for (let i = 0; i < a.length; i++) r |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return r === 0;
}

async function pbkdf2(password, salt, iter) {
  const key = await crypto.subtle.importKey("raw", enc.encode(password), "PBKDF2", false, ["deriveBits"]);
  return crypto.subtle.deriveBits({ name: "PBKDF2", hash: "SHA-256", salt, iterations: iter }, key, 256);
}
async function hashPw(pw) {
  const salt = crypto.getRandomValues(new Uint8Array(16));
  return `pbkdf2_sha256$${PBKDF2_ITER}$${b64(salt)}$${b64(await pbkdf2(pw, salt, PBKDF2_ITER))}`;
}
async function verifyPw(stored, pw) {
  const [alg, it, s, h] = String(stored).split("$");
  if (alg !== "pbkdf2_sha256") return false; // eski (werkzeug) xesh — botda parolni yangilash kerak
  const salt = Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
  return safeEq(b64(await pbkdf2(pw, salt, Number(it))), h);
}

const fmtDt = (ts) => {
  const d = new Date((ts + 5 * 3600) * 1000); // Toshkent
  const p = (n) => String(n).padStart(2, "0");
  return `${p(d.getUTCDate())}.${p(d.getUTCMonth() + 1)}.${d.getUTCFullYear()} ${p(d.getUTCHours())}:${p(d.getUTCMinutes())}`;
};
const money = (n, lang = "uz") => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, " ") + (lang === "ru" ? " сум" : " so'm");
const TRIAL = { days: 1, tier: "pro", title: { uz: "🎁 Bepul sinov (1 kun)", ru: "🎁 Бесплатный тест (1 день)" } };
const plan = (k) => (k === "trial" ? TRIAL : PLANS[k]);
const planTitle = (k, lang = "uz") => plan(k).title[lang] || plan(k).title.uz;
const TRIAL_TXT = {
  uz: { sent: "🎁 So'rovingiz adminga yuborildi. Tasdiqlansa, 1 kunlik bepul sinov ochiladi.", used: "Bepul sinov har akkauntga faqat bir marta beriladi." },
  ru: { sent: "🎁 Запрос отправлен администратору. После подтверждения откроется бесплатный тест на 1 день.", used: "Бесплатный тест даётся только один раз на аккаунт." },
};
const fmt = (s, kw = {}) => s.replace(/\{(\w+)\}/g, (m, k) => (k in kw ? kw[k] : m));
const redact = (s, env) => String(s).split(env.BOT_TOKEN || "\u0000").join("<TOKEN>").replace(/bot\d+:[A-Za-z0-9_-]+/g, "bot<TOKEN>");

// ------------------------------------------------------------------ baza
class Db {
  constructor(env) { this.d = env.DB; this.env = env; }
  q(sql, ...a) { return this.d.prepare(sql).bind(...a); }
  first(sql, ...a) { return this.q(sql, ...a).first(); }
  async all(sql, ...a) { return (await this.q(sql, ...a).all()).results; }
  run(sql, ...a) { return this.q(sql, ...a).run(); }

  async setting(k, def) { const r = await this.first("SELECT value FROM settings WHERE key=?", k); return r ? r.value : def; }
  setSetting(k, v) { return this.run("INSERT OR REPLACE INTO settings(key,value) VALUES(?,?)", k, String(v)); }
  cardNumber() { return this.setting("card_number", this.env.CARD_NUMBER || DEFAULTS.CARD_NUMBER); }
  cardOwner() { return this.setting("card_owner", this.env.CARD_OWNER || DEFAULTS.CARD_OWNER); }
  support() { return this.setting("support", this.env.SUPPORT_CONTACT || DEFAULTS.SUPPORT_CONTACT); }
  channel() { return this.setting("channel", DEFAULTS.CHANNEL_URL); }
  async price(k) { const v = await this.setting("price_" + k); return v && /^\d+$/.test(v) ? Number(v) : PLANS[k].price; }
  async maxDevices() { const v = await this.setting("max_devices"); return v && /^\d+$/.test(v) && +v > 0 ? +v : DEFAULTS.MAX_DEVICES; }

  userByTg(id) { return this.first("SELECT * FROM users WHERE tg_id=?", id); }
  userByName(u) { return this.first("SELECT * FROM users WHERE username=?", u); }
  userById(id) { return this.first("SELECT * FROM users WHERE id=?", id); }
  async createUser(tg, tgName, username, pw) {
    await this.run("INSERT INTO users(tg_id,tg_username,username,pw_hash,created_at) VALUES(?,?,?,?,?)", tg, tgName || null, username, await hashPw(pw), now());
  }
  async setPassword(userId, pw) { await this.run("UPDATE users SET pw_hash=? WHERE id=?", await hashPw(pw), userId); }
  setBanned(u, b) { return this.run("UPDATE users SET banned=? WHERE username=?", b ? 1 : 0, u); }

  tier(u) { const t = now(); return u.pro_until > t ? "pro" : u.sub_until > t ? "basic" : null; }
  async extend(userId, planKey, days, tier) {
    days = days ?? plan(planKey).days;
    tier = tier || (planKey ? plan(planKey).tier : "basic");
    const r = await this.first("SELECT sub_until, pro_until FROM users WHERE id=?", userId);
    let pro = r.pro_until, sub;
    if (tier === "pro") { pro = Math.max(r.pro_until, now()) + days * 86400; sub = Math.max(r.sub_until, pro); }
    else sub = Math.max(r.sub_until, now()) + days * 86400;
    await this.run("UPDATE users SET sub_until=?, pro_until=?, plan=? WHERE id=?", sub, pro, planKey || (tier === "pro" ? "manual_pro" : "manual"), userId);
    return tier === "pro" ? pro : sub;
  }

  // qurilma va sessiya
  async bindDevice(userId, dev) {
    if (await this.first("SELECT 1 FROM devices WHERE user_id=? AND device_id=?", userId, dev)) {
      await this.run("UPDATE devices SET last_seen=? WHERE user_id=? AND device_id=?", now(), userId, dev);
      return true;
    }
    const n = (await this.first("SELECT COUNT(*) n FROM devices WHERE user_id=?", userId)).n;
    if (n >= (await this.maxDevices())) return false;
    await this.run("INSERT OR IGNORE INTO devices(user_id,device_id,first_seen,last_seen) VALUES(?,?,?,?)", userId, dev, now(), now());
    return true;
  }
  async deviceCount(userId) { return (await this.first("SELECT COUNT(*) n FROM devices WHERE user_id=?", userId)).n; }
  async resetDevices(userId) {
    await this.d.batch([this.q("DELETE FROM devices WHERE user_id=?", userId), this.q("DELETE FROM sessions WHERE user_id=?", userId)]);
  }
  async createSession(userId, dev) {
    const token = b64url(crypto.getRandomValues(new Uint8Array(32)));
    await this.d.batch([
      this.q("DELETE FROM sessions WHERE user_id=? AND device_id=?", userId, dev),
      this.q("INSERT INTO sessions(token_hash,user_id,device_id,created_at,last_seen) VALUES(?,?,?,?,?)", await sha256(token), userId, dev, now(), now()),
    ]);
    return token;
  }
  async userByToken(token, dev) {
    const h = await sha256(token);
    const u = await this.first("SELECT u.*, s.device_id AS session_device FROM sessions s JOIN users u ON u.id=s.user_id WHERE s.token_hash=?", h);
    if (!u || (dev !== undefined && u.session_device !== dev)) return null;
    await this.run("UPDATE sessions SET last_seen=? WHERE token_hash=?", now(), h);
    return u;
  }
  async deleteSession(token) { await this.run("DELETE FROM sessions WHERE token_hash=?", await sha256(token)); }

  // login urinishlari
  async tooMany(key) {
    await this.run("DELETE FROM login_attempts WHERE ts<?", now() - 900);
    return (await this.first("SELECT COUNT(*) n FROM login_attempts WHERE key=?", key)).n >= 8;
  }
  addAttempt(key) { return this.run("INSERT INTO login_attempts(key,ts) VALUES(?,?)", key, now()); }
  clearAttempts(key) { return this.run("DELETE FROM login_attempts WHERE key=?", key); }

  // to'lovlar
  async createPayment(userId, plan, fileId) {
    return (await this.run("INSERT INTO payments(user_id,plan,amount,photo_file_id,created_at) VALUES(?,?,?,?,?)", userId, plan, await this.price(plan), fileId, now())).meta.last_row_id;
  }
  async decide(pid, approve, adminId) {
    const r = await this.run("UPDATE payments SET status=?, decided_at=?, decided_by=? WHERE id=? AND status='pending'", approve ? "approved" : "rejected", now(), adminId, pid);
    if (!r.meta.changes) return null;
    const p = await this.first("SELECT * FROM payments WHERE id=?", pid);
    const until = approve ? await this.extend(p.user_id, p.plan) : null;
    return { p, until };
  }
  pending() { return this.all("SELECT p.*, u.username, u.tg_username FROM payments p JOIN users u ON u.id=p.user_id WHERE p.status='pending' ORDER BY p.id"); }
  async stats() {
    const t = now();
    const [a, b, c, d, e, f] = await this.d.batch([
      this.q("SELECT COUNT(*) n FROM users"), this.q("SELECT COUNT(*) n FROM users WHERE sub_until>?", t),
      this.q("SELECT COALESCE(SUM(amount),0) n FROM payments WHERE status='approved'"), this.q("SELECT COUNT(*) n FROM payments WHERE status='pending'"),
      this.q("SELECT COUNT(*) n FROM users WHERE pro_until>?", t), this.q("SELECT COUNT(*) n FROM bot_users WHERE blocked=0"),
    ]);
    return { users: a.results[0].n, active: b.results[0].n, income: c.results[0].n, pending: d.results[0].n, pro: e.results[0].n, botUsers: f.results[0].n };
  }

  // bot holati
  async getState(id) { const r = await this.first("SELECT state,data FROM tg_state WHERE tg_id=?", id); return r ? [r.state, r.data] : [null, null]; }
  setState(id, st, data = null) {
    return st === null ? this.run("DELETE FROM tg_state WHERE tg_id=?", id) : this.run("INSERT OR REPLACE INTO tg_state(tg_id,state,data) VALUES(?,?,?)", id, st, data);
  }
  async touch(id) {
    await this.d.batch([this.q("INSERT OR IGNORE INTO bot_users(tg_id, first_seen) VALUES(?,?)", id, now()), this.q("UPDATE bot_users SET blocked=0 WHERE tg_id=?", id)]);
  }
  async lang(id) { const r = await this.first("SELECT lang FROM bot_users WHERE tg_id=?", id); return r && LANGS.includes(r.lang) ? r.lang : null; }
  async setLang(id, l) { await this.touch(id); await this.run("UPDATE bot_users SET lang=? WHERE tg_id=?", l, id); }
  markBlocked(id) { return this.run("UPDATE bot_users SET blocked=1 WHERE tg_id=?", id); }
  async dbAdmins() { return (await this.all("SELECT tg_id FROM admins ORDER BY added_at")).map((r) => r.tg_id); }
  addAdmin(id, by) { return this.run("INSERT OR IGNORE INTO admins(tg_id, added_by, added_at) VALUES(?,?,?)", id, by, now()); }
  async removeAdmin(id) { return (await this.run("DELETE FROM admins WHERE tg_id=?", id)).meta.changes; }
}

// ------------------------------------------------------------------ Telegram
async function tgCall(env, method, params) {
  const base = env.TG_API || "https://api.telegram.org";
  for (let attempt = 0; attempt < 3; attempt++) {
    try {
      const r = await fetch(`${base}/bot${env.BOT_TOKEN}/${method}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(params) });
      return await r.json();
    } catch (e) {
      if (attempt === 2) { console.log("telegram xato:", method, redact(e, env)); return { ok: false }; }
      await new Promise((r) => setTimeout(r, 400 * (attempt + 1)));
    }
  }
}

class Bot {
  constructor(env, db) { this.env = env; this.db = db; this.buffer = null; this.owners = String(env.ADMIN_IDS || "").split(",").map((s) => s.trim()).filter((s) => /^-?\d+$/.test(s)).map(Number); }
  tg(method, p) { return tgCall(this.env, method, p); }
  isOwner(id) { return this.owners.includes(id); }
  async isAdmin(id) { return this.isOwner(id) || (await this.db.dbAdmins()).includes(id); }
  async allAdmins() { return [...new Set([...this.owners, ...(await this.db.dbAdmins())])]; }
  async L(id) { return (await this.db.lang(id)) || "uz"; }
  async t(id, key, kw) { return fmt(T[await this.L(id)][key], kw); }

  async menu(id) {
    const t = T[await this.L(id)];
    const rows = [[{ text: t.btn_reg }, { text: t.btn_buy }], [{ text: t.btn_me }, { text: t.btn_help }], [{ text: t.btn_channel }, { text: t.btn_lang }]];
    if (await this.isAdmin(id)) rows.push([{ text: BTN_ADMIN }]);
    return { keyboard: rows, resize_keyboard: true };
  }
  async channelKb(id) { return { inline_keyboard: [[{ text: T[await this.L(id)].channel_btn, url: await this.db.channel() }]] }; }
  langKb() { return { inline_keyboard: [[{ text: "🇺🇿 O'zbekcha", callback_data: "lang:uz" }, { text: "🇷🇺 Русский", callback_data: "lang:ru" }]] }; }
  async plansKb(lang) {
    const rows = [];
    for (const k of Object.keys(PLANS)) rows.push([{ text: `${planTitle(k, lang)} — ${money(await this.db.price(k), lang)}`, callback_data: `plan:${k}` }]);
    rows.push([{ text: TRIAL.title[lang] || TRIAL.title.uz, callback_data: "trial" }]);
    return { inline_keyboard: rows };
  }

  async say(chat, text, kb) {
    const p = { chat_id: chat, text, parse_mode: "HTML", disable_web_page_preview: true };
    if (kb === "menu") kb = await this.menu(chat);
    if (kb) p.reply_markup = kb;
    if (this.buffer) { this.buffer.push(p); return { ok: true }; }
    return this.tg("sendMessage", p);
  }

  /** Webhook: javoblar yig'iladi, oxirgisi Telegram so'roviga javob ichida qaytadi. */
  async handleWebhook(update) {
    this.buffer = [];
    try { await this.handle(update); } finally {
      var msgs = this.buffer; this.buffer = null;
    }
    for (const p of msgs.slice(0, -1)) await this.tg("sendMessage", p);
    return msgs.length ? { method: "sendMessage", ...msgs[msgs.length - 1] } : null;
  }

  async handle(update) {
    if (update.callback_query) return this.onCallback(update.callback_query);
    const msg = update.message;
    if (!msg || msg.chat?.type !== "private") return;
    const uid = msg.from.id, chat = msg.chat.id, text = (msg.text || "").trim();
    await this.db.touch(uid);
    const [state, data] = await this.db.getState(uid);
    if (state === "bc_wait" && (await this.isAdmin(uid)) && !text.startsWith("/") && !(text in ACTIONS) && text !== BTN_ADMIN) return this.bcPreview(uid, chat, msg);
    if (text.startsWith("/")) return this.onCommand(msg, uid, chat, text);
    if (!(await this.db.lang(uid))) return this.say(chat, T.uz.choose_lang, this.langKb());
    if (text === BTN_ADMIN && (await this.isAdmin(uid))) { await this.db.setState(uid, null); return this.say(chat, await this.adminText(), this.adminKb()); }
    if (text in ACTIONS) { await this.db.setState(uid, null); return this["act_" + ACTIONS[text].slice(4)](msg, uid, chat); }
    if (state === "reg_username") return this.regUsername(uid, chat, text);
    if (state === "reg_password") return this.regPassword(msg, uid, chat, text, data);
    if (state === "newpw") return this.newPassword(msg, uid, chat, text);
    if (state === "pay_wait_photo") return this.payPhoto(msg, uid, chat, data);
    if (state === "admin_set" && (await this.isAdmin(uid))) return this.adminSet(uid, chat, data, text);
    if (state === "admin_add" && this.isOwner(uid)) return this.adminAdd(uid, chat, text);
    return this.say(chat, await this.t(uid, "menu_hint"), "menu");
  }

  async onCommand(msg, uid, chat, text) {
    let [cmd, ...args] = text.split(/\s+/);
    cmd = cmd.split("@")[0].toLowerCase();
    if (cmd === "/start") {
      await this.db.setState(uid, null);
      if (!(await this.db.lang(uid))) return this.say(chat, T.uz.choose_lang, this.langKb());
      return this.welcome(chat);
    }
    if (["/lang", "/til", "/язык"].includes(cmd)) return this.say(chat, T.uz.choose_lang, this.langKb());
    if (cmd === "/cancel") { await this.db.setState(uid, null); return this.say(chat, await this.t(uid, "cancelled"), "menu"); }
    if (cmd === "/password" || cmd === "/parol") return this.startNewPassword(uid, chat);
    if (await this.isAdmin(uid)) {
      if (cmd === "/admin") { await this.db.setState(uid, null); return this.say(chat, await this.adminText(), this.adminKb()); }
      if (cmd === "/pending") return this.adminPending(chat);
      if (cmd === "/stats") return this.say(chat, await this.adminText());
      if (cmd === "/grant" && (args.length === 2 || args.length === 3) && /^\d+$/.test(args[1])) {
        const u = await this.db.userByName(args[0]);
        if (!u) return this.say(chat, "Bunday username topilmadi.");
        const tier = "pro"; // bitta turdagi obuna
        const until = await this.db.extend(u.id, null, Number(args[1]), tier);
        await this.say(u.tg_id, await this.t(u.tg_id, "gift", { days: args[1], until: fmtDt(until) }));
        return this.say(chat, `✅ ${u.username}: obuna ${fmtDt(until)} gacha.`);
      }
      if (cmd === "/reset_device" && args.length === 1) {
        const u = await this.db.userByName(args[0]);
        if (!u) return this.say(chat, "Bunday username topilmadi.");
        await this.db.resetDevices(u.id);
        await this.say(u.tg_id, await this.t(u.tg_id, "device_reset"));
        return this.say(chat, `✅ ${u.username}: kompyuter bog'lanishi tozalandi. Keyingi kirgan kompyuterga bog'lanadi.`);
      }
      if ((cmd === "/ban" || cmd === "/unban") && args.length === 1) {
        const r = await this.db.setBanned(args[0], cmd === "/ban");
        return this.say(chat, r.meta.changes ? "Bajarildi." : "Bunday username topilmadi.");
      }
      if (cmd === "/user" && args.length === 1) {
        const u = await this.db.userByName(args[0]);
        if (!u) return this.say(chat, "Topilmadi.");
        const tier = this.db.tier(u);
        return this.say(chat, `<b>${u.username}</b> (tg: ${u.tg_id})\nObuna: ${tier ? fmtDt(Math.max(u.pro_until, u.sub_until)) + " gacha" : "yo‘q"}\n` +
          `Blok: ${u.banned ? "ha" : "yo‘q"}\nKompyuter: ${await this.db.deviceCount(u.id)}/${await this.db.maxDevices()}`);
      }
      if (cmd === "/broadcast_status") return this.bcStatus(chat);
    }
    return this.say(chat, await this.t(uid, "menu_hint"), "menu");
  }

  async welcome(chat) {
    await this.say(chat, await this.t(chat, "welcome"), "menu");
    return this.say(chat, await this.t(chat, "channel_line"), await this.channelKb(chat));
  }

  // ---------- menyu
  async act_reg(msg, uid, chat) {
    const u = await this.db.userByTg(uid);
    if (u) return this.say(chat, await this.t(uid, "have_account", { u: u.username }), "menu");
    await this.db.setState(uid, "reg_username");
    return this.say(chat, await this.t(uid, "ask_username"));
  }
  async act_buy(msg, uid, chat) {
    if (!(await this.db.userByTg(uid))) return this.say(chat, await this.t(uid, "need_account"), "menu");
    return this.say(chat, await this.t(uid, "choose_plan"), await this.plansKb(await this.L(uid)));
  }
  async act_me(msg, uid, chat) {
    const u = await this.db.userByTg(uid);
    if (!u) return this.say(chat, await this.t(uid, "no_account"), "menu");
    const tier = this.db.tier(u);
    const sub = tier === "pro" ? await this.t(uid, "sub_pro", { until: fmtDt(u.pro_until) })
      : tier === "basic" ? await this.t(uid, "sub_basic", { until: fmtDt(u.sub_until) }) : await this.t(uid, "sub_none");
    const pc = (await this.db.deviceCount(u.id)) ? await this.t(uid, "pc_bound") : await this.t(uid, "pc_free");
    let text = await this.t(uid, "me", { u: u.username, sub, pc, support: await this.db.support() });
    if (!String(u.pw_hash).startsWith("pbkdf2_sha256$")) text += "\n\n🔑 /password";
    return this.say(chat, text, "menu");
  }
  async act_help(msg, uid, chat) {
    await this.say(chat, (await this.t(uid, "help", { support: await this.db.support() })) + "\n\n🔑 /password", "menu");
    return this.say(chat, await this.t(uid, "channel_line"), await this.channelKb(uid));
  }
  async act_channel(msg, uid, chat) { return this.say(chat, await this.t(uid, "channel_line"), await this.channelKb(uid)); }
  async act_lang(msg, uid, chat) { return this.say(chat, T.uz.choose_lang, this.langKb()); }

  // ---------- ro'yxatdan o'tish va parol
  async regUsername(uid, chat, text) {
    if (!USERNAME_RE.test(text)) return this.say(chat, await this.t(uid, "bad_username"));
    if (await this.db.userByName(text)) return this.say(chat, await this.t(uid, "username_taken"));
    await this.db.setState(uid, "reg_password", text);
    return this.say(chat, await this.t(uid, "ask_password", { u: text }));
  }
  async regPassword(msg, uid, chat, text, username) {
    await this.tg("deleteMessage", { chat_id: chat, message_id: msg.message_id });
    if (text.length < 6 || text.length > 64) return this.say(chat, await this.t(uid, "bad_password"));
    try { await this.db.createUser(uid, msg.from.username, username, text); }
    catch { await this.db.setState(uid, null); return this.say(chat, await this.t(uid, "reg_fail"), "menu"); }
    await this.db.setState(uid, null);
    return this.say(chat, await this.t(uid, "reg_ok", { u: username }), "menu");
  }
  async startNewPassword(uid, chat) {
    if (!(await this.db.userByTg(uid))) return this.say(chat, await this.t(uid, "no_account"), "menu");
    await this.db.setState(uid, "newpw");
    const ru = (await this.L(uid)) === "ru";
    return this.say(chat, ru ? "🔑 Напишите новый пароль (минимум 6 символов). Отмена: /cancel" : "🔑 Yangi parol yozing (kamida 6 belgi). Bekor qilish: /cancel");
  }
  async newPassword(msg, uid, chat, text) {
    await this.tg("deleteMessage", { chat_id: chat, message_id: msg.message_id });
    if (text.length < 6 || text.length > 64) return this.say(chat, await this.t(uid, "bad_password"));
    const u = await this.db.userByTg(uid);
    await this.db.setPassword(u.id, text);
    await this.db.setState(uid, null);
    const ru = (await this.L(uid)) === "ru";
    return this.say(chat, ru ? "✅ Пароль обновлён. Входите в приложение с новым паролем." : "✅ Parol yangilandi. Ilovaga yangi parol bilan kiring.", "menu");
  }

  // ---------- tugmalar
  async onCallback(cb) {
    const uid = cb.from.id, chat = cb.message.chat.id, data = cb.data || "";
    await this.tg("answerCallbackQuery", { callback_query_id: cb.id });
    await this.db.touch(uid);
    if (data.startsWith("lang:") && LANGS.includes(data.slice(5))) {
      await this.db.setLang(uid, data.slice(5));
      await this.say(chat, await this.t(uid, "lang_set"));
      return this.welcome(chat);
    }
    if (data === "trial") return this.trialRequest(uid, chat);
    if (data.startsWith("plan:")) {
      const key = data.slice(5);
      if (!PLANS[key] || !(await this.db.userByTg(uid))) return;
      await this.db.setState(uid, "pay_wait_photo", key);
      const lang = await this.L(uid);
      return this.say(chat, await this.t(uid, "pay", { plan: planTitle(key, lang), price: money(await this.db.price(key), lang), card: await this.db.cardNumber(), owner: await this.db.cardOwner() }));
    }
    if (!(await this.isAdmin(uid))) return;
    if (data.startsWith("adm:")) {
      const k = data.slice(4);
      if (ADMIN_FIELDS[k]) { await this.db.setState(uid, "admin_set", k); return this.say(chat, ADMIN_FIELDS[k][1] + "\n\nBekor qilish: /cancel"); }
      return;
    }
    if (data === "adm_pending") return this.adminPending(chat);
    if (data === "adm_admins") return this.adminsView(uid, chat);
    if (data === "adm_add" && this.isOwner(uid)) {
      await this.db.setState(uid, "admin_add");
      return this.say(chat, "Yangi adminning Telegram ID raqamini yozing.\n<i>U @userinfobot ga /start yozib, o'z ID'sini bilib oladi.</i>\n\nBekor qilish: /cancel");
    }
    if (data.startsWith("adm_del:") && this.isOwner(uid)) {
      const n = await this.db.removeAdmin(Number(data.slice(8)));
      await this.say(chat, n ? "✅ Admin o'chirildi." : "Topilmadi.");
      return this.adminsView(uid, chat);
    }
    if (data === "adm_bc") {
      await this.db.setState(uid, "bc_wait");
      return this.say(chat, `📣 Hammaga yuboriladigan xabarni yuboring (matn, rasm, video yoki boshqa).\nHozir bot obunachilari: <b>${(await this.db.stats()).botUsers}</b>\n\nBekor qilish: /cancel`);
    }
    if (data.startsWith("bc_go:")) {
      const [fromChat, mid] = data.slice(6).split(":").map(Number);
      if (await this.db.first("SELECT id FROM broadcasts WHERE status='running'")) return this.say(chat, "⏳ Oldingi tarqatish hali tugamagan. /broadcast_status");
      await this.db.run("INSERT INTO broadcasts(admin_id, from_chat, message_id, created_at) VALUES(?,?,?,?)", uid, fromChat, mid, now());
      await this.db.setState(uid, null);
      this.startPump = true;
      return this.say(chat, "🚀 Tarqatish boshlandi (har daqiqada davom etadi). Holat: /broadcast_status");
    }
    if (data === "bc_cancel") { await this.db.setState(uid, null); return this.say(chat, "Bekor qilindi."); }
    if (data === "bc_more") { await pump(this.env, this.db, 25); return this.bcStatus(chat); }
    if (data.startsWith("ok:") || data.startsWith("no:")) {
      const approve = data.startsWith("ok:");
      const res = await this.db.decide(Number(data.slice(3)), approve, uid);
      if (!res) return this.say(chat, "Bu to'lov allaqachon ko'rib chiqilgan.");
      const { p, until } = res;
      const u = await this.db.userById(p.user_id);
      const verdict = `${approve ? "✅ TASDIQLANDI" : "❌ RAD ETILDI"}\n#${p.id} · ${u.username} · ${planTitle(p.plan)} · ${money(p.amount)}`;
      if (p.plan === "trial") await this.tg("editMessageText", { chat_id: chat, message_id: cb.message.message_id, text: verdict });
      else await this.tg("editMessageCaption", { chat_id: chat, message_id: cb.message.message_id, caption: verdict });
      const lang = await this.L(u.tg_id);
      // foydalanuvchiga — tashqi yo'l bilan (bu webhook admin chatiga tegishli)
      const send = (text, kb) => this.tg("sendMessage", { chat_id: u.tg_id, text, parse_mode: "HTML", disable_web_page_preview: true, reply_markup: kb });
      if (approve) {
        await send(await this.t(u.tg_id, "approved", { plan: planTitle(p.plan, lang), until: fmtDt(until) }), await this.menu(u.tg_id));
        await send(await this.t(u.tg_id, "channel_line"), await this.channelKb(u.tg_id));
      } else await send(await this.t(u.tg_id, "rejected", { support: await this.db.support() }), await this.menu(u.tg_id));
    }
  }

  // ---------- bepul sinov (admin tasdiqlaydi — ko'p akkaunt ochib suiiste'mol qilinmasin)
  async trialRequest(uid, chat) {
    const user = await this.db.userByTg(uid);
    if (!user) return this.say(chat, await this.t(uid, "need_account"), "menu");
    const tx = TRIAL_TXT[await this.L(uid)];
    if (await this.db.first("SELECT 1 FROM payments WHERE user_id=? AND plan='trial' AND status IN ('pending','approved')", user.id)) return this.say(chat, tx.used);
    const pid = (await this.db.run("INSERT INTO payments(user_id,plan,amount,photo_file_id,created_at) VALUES(?,?,?,?,?)", user.id, "trial", 0, null, now())).meta.last_row_id;
    for (const admin of await this.allAdmins()) await this.trialToAdmin(admin, pid, user.username, user.tg_username);
    return this.say(chat, tx.sent, "menu");
  }
  async trialToAdmin(chat, pid, username, tgUsername) {
    const n = (await this.db.first("SELECT COUNT(*) n FROM users")).n;
    return this.tg("sendMessage", { chat_id: chat, parse_mode: "HTML",
      text: `🎁 Bepul sinov so'rovi #${pid}\nUser: <b>${username}</b> (@${tgUsername || "-"})\nTasdiqlansa — 1 kunlik obuna.\n<i>Jami akkauntlar: ${n}</i>`,
      reply_markup: { inline_keyboard: [[{ text: "✅ Tasdiqlash", callback_data: `ok:${pid}` }, { text: "❌ Rad etish", callback_data: `no:${pid}` }]] } });
  }

  // ---------- to'lov
  async payPhoto(msg, uid, chat, planKey) {
    let fileId = null;
    if (msg.photo) fileId = msg.photo[msg.photo.length - 1].file_id;
    else if ((msg.document?.mime_type || "").startsWith("image/")) fileId = msg.document.file_id;
    if (!fileId) return this.say(chat, await this.t(uid, "send_photo"));
    const user = await this.db.userByTg(uid);
    if (!user || !PLANS[planKey]) { await this.db.setState(uid, null); return this.say(chat, await this.t(uid, "error_restart"), "menu"); }
    const pid = await this.db.createPayment(user.id, planKey, fileId);
    await this.db.setState(uid, null);
    const price = await this.db.price(planKey);
    for (const admin of await this.allAdmins()) {
      await this.tg("sendPhoto", { chat_id: admin, photo: fileId,
        caption: `💳 To'lov #${pid}\nUser: ${user.username} (@${user.tg_username || "-"})\nTarif: ${planTitle(planKey)} · ${money(price)}`,
        reply_markup: { inline_keyboard: [[{ text: "✅ Tasdiqlash", callback_data: `ok:${pid}` }, { text: "❌ Rad etish", callback_data: `no:${pid}` }]] } });
    }
    return this.say(chat, await this.t(uid, "check_received"), "menu");
  }

  // ---------- admin
  async adminText() {
    const db = this.db, s = await db.stats();
    const lines = ["⚙️ <b>Admin panel</b>\n", "Hozirgi sozlamalar:", `💳 Karta: <code>${await db.cardNumber()}</code>`, `👤 Egasi: ${await db.cardOwner()}`,
      `📞 Aloqa: ${await db.support()}`, `📢 Kanal: ${await db.channel()}`, `💻 1 akkaunt = ${await db.maxDevices()} ta kompyuter`];
    for (const k of Object.keys(PLANS)) lines.push(`💰 ${planTitle(k)}: ${money(await db.price(k))}`);
    lines.push(`\n📊 Bot obunachilari: ${s.botUsers} · Akkauntlar: ${s.users}\nFaol obuna: ${s.active}\nKutilayotgan cheklar: ${s.pending} · Tushum: ${money(s.income)}`);
    lines.push("\nO'zgartirish uchun tugmani bosing 👇");
    return lines.join("\n");
  }
  adminKb() {
    const rows = Object.entries(ADMIN_FIELDS).map(([k, [name]]) => [{ text: name, callback_data: `adm:${k}` }]);
    rows.push([{ text: "📣 Xabar yuborish (hammaga)", callback_data: "adm_bc" }]);
    rows.push([{ text: "👮 Adminlar", callback_data: "adm_admins" }, { text: "🧾 Kutilayotgan cheklar", callback_data: "adm_pending" }]);
    return { inline_keyboard: rows };
  }
  async adminSet(uid, chat, key, text) {
    let v = text.trim();
    if (key === "max_devices") { if (!/^\d+$/.test(v) || +v < 1 || +v > 10) return this.say(chat, "❌ 1 dan 10 gacha raqam yozing yoki /cancel:"); }
    else if (key.startsWith("price_")) {
      const d = v.replace(/[ ,.]/g, "");
      if (!/^\d+$/.test(d) || +d < 1000 || +d > 100000000) return this.say(chat, "❌ Faqat raqam yozing (masalan 50000). Qayta yozing yoki /cancel:");
      v = String(+d);
    } else if (key === "card_number") {
      const d = v.replace(/ /g, "");
      if (!/^\d{12,19}$/.test(d)) return this.say(chat, "❌ Karta raqami 12–19 ta raqamdan iborat bo'lishi kerak. Qayta yozing yoki /cancel:");
      v = d.match(/.{1,4}/g).join(" ");
    } else if (key === "channel") { if (!/^https:\/\/t\.me\/\S+$/.test(v)) return this.say(chat, "❌ Havola https://t.me/ bilan boshlanishi kerak. Qayta yozing yoki /cancel:"); }
    else if (v.length < 1 || v.length > 100) return this.say(chat, "❌ 1–100 belgi bo'lishi kerak. Qayta yozing yoki /cancel:");
    await this.db.setSetting(key, v);
    await this.db.setState(uid, null);
    await this.say(chat, `✅ Saqlandi: ${ADMIN_FIELDS[key][0]}`, "menu");
    return this.say(chat, await this.adminText(), this.adminKb());
  }
  async adminsView(uid, chat) {
    const extra = await this.db.dbAdmins();
    const lines = ["👮 <b>Adminlar</b>\n", "Asosiy (o'rnatishda kiritilgan):", ...(this.owners.length ? this.owners.map((a) => `• <code>${a}</code>`) : ["—"]),
      "\nQo'shilganlar:", ...(extra.length ? extra.map((a) => `• <code>${a}</code>`) : ["—"])];
    let kb = null;
    if (this.isOwner(uid)) kb = { inline_keyboard: [[{ text: "➕ Admin qo'shish", callback_data: "adm_add" }], ...extra.map((a) => [{ text: `➖ ${a} ni o'chirish`, callback_data: `adm_del:${a}` }])] };
    else lines.push("\n<i>Admin qo'shish/o'chirish faqat asosiy admin uchun.</i>");
    return this.say(chat, lines.join("\n"), kb);
  }
  async adminAdd(uid, chat, text) {
    const v = text.trim();
    if (!/^-?\d+$/.test(v)) return this.say(chat, "❌ Faqat raqam (Telegram ID) yozing yoki /cancel:");
    await this.db.addAdmin(Number(v), uid);
    await this.db.setState(uid, null);
    await this.tg("sendMessage", { chat_id: Number(v), text: "👮 Sizga Dublix botida admin huquqi berildi. /admin", parse_mode: "HTML" });
    await this.say(chat, `✅ <code>${v}</code> admin qilindi. U botga /start yozgan bo'lishi kerak.`);
    return this.adminsView(uid, chat);
  }
  async adminPending(chat) {
    const rows = await this.db.pending();
    if (!rows.length) return this.say(chat, "Kutilayotgan to'lov yo'q ✅");
    for (const p of rows) {
      if (p.plan === "trial") { await this.trialToAdmin(chat, p.id, p.username, p.tg_username); continue; }
      await this.tg("sendPhoto", { chat_id: chat, photo: p.photo_file_id, caption: `💳 #${p.id} · ${p.username} · ${planTitle(p.plan)} · ${money(p.amount)}`,
        reply_markup: { inline_keyboard: [[{ text: "✅ Tasdiqlash", callback_data: `ok:${p.id}` }, { text: "❌ Rad etish", callback_data: `no:${p.id}` }]] } });
    }
  }

  // ---------- xabar tarqatish
  async bcPreview(uid, chat, msg) {
    await this.db.setState(uid, "bc_confirm");
    await this.tg("sendMessage", { chat_id: chat, text: "👇 Xabar shunday ko'rinadi:" });
    await this.tg("copyMessage", { chat_id: chat, from_chat_id: chat, message_id: msg.message_id });
    const n = (await this.db.stats()).botUsers;
    return this.say(chat, `Shu xabar <b>${n}</b> kishiga yuborilsinmi?`, { inline_keyboard: [[
      { text: `✅ Yuborish (${n})`, callback_data: `bc_go:${chat}:${msg.message_id}` }, { text: "❌ Bekor qilish", callback_data: "bc_cancel" }]] });
  }
  async bcStatus(chat) {
    const b = await this.db.first("SELECT * FROM broadcasts WHERE status='running' ORDER BY id LIMIT 1");
    if (!b) return this.say(chat, "Hozir faol tarqatish yo'q.");
    return this.say(chat, `⏳ Tarqatish davom etmoqda.\nYuborildi: <b>${b.sent}</b> · Yetmadi: ${b.failed}\nJami obunachilar: ${(await this.db.stats()).botUsers}`,
      { inline_keyboard: [[{ text: "▶️ Tezlashtirish", callback_data: "bc_more" }]] });
  }
}

/** Tarqatish navbatidan `limit` ta xabar yuboradi (cron har daqiqada chaqiradi). */
async function pump(env, db, limit = 200) {
  const b = await db.first("SELECT * FROM broadcasts WHERE status='running' ORDER BY id LIMIT 1");
  if (!b) return;
  const ids = (await db.all("SELECT tg_id FROM bot_users WHERE blocked=0 AND tg_id>? ORDER BY tg_id LIMIT ?", b.cursor, limit)).map((r) => r.tg_id);
  let sent = 0, failed = 0, last = b.cursor, stopped = false;
  for (const id of ids) {
    const r = await tgCall(env, "copyMessage", { chat_id: id, from_chat_id: b.from_chat, message_id: b.message_id });
    if (r.ok) sent++;
    else if (r.error_code === 429) { stopped = true; break; }
    else { failed++; if (r.error_code === 400 || r.error_code === 403) await db.markBlocked(id); }
    last = id;
    await new Promise((res) => setTimeout(res, 40));
  }
  const done = !stopped && ids.length < limit;
  await db.run("UPDATE broadcasts SET cursor=?, sent=sent+?, failed=failed+?, status=? WHERE id=?", last, sent, failed, done ? "done" : "running", b.id);
  if (done) {
    const f = await db.first("SELECT * FROM broadcasts WHERE id=?", b.id);
    await tgCall(env, "sendMessage", { chat_id: f.admin_id, text: `✅ Tarqatish tugadi.\nYuborildi: <b>${f.sent}</b> · Yetmadi: ${f.failed}`, parse_mode: "HTML" });
  }
}

/** BOT_TOKEN kiritilgach (yoki almashtirilgach) webhook'ni avtomatik o'rnatadi — cron har daqiqada tekshiradi. */
async function ensureWebhook(env, db) {
  if (!env.BOT_TOKEN || !env.WEBHOOK_SECRET || !env.PUBLIC_URL) return;
  const mark = await sha256(env.BOT_TOKEN + "|" + env.WEBHOOK_SECRET + "|" + env.PUBLIC_URL);
  if ((await db.setting("webhook_mark")) === mark) return;
  const r = await tgCall(env, "setWebhook", { url: `${env.PUBLIC_URL}/tg/${env.WEBHOOK_SECRET}`, secret_token: env.WEBHOOK_SECRET,
    allowed_updates: ["message", "callback_query"], drop_pending_updates: false });
  console.log("setWebhook:", r && r.ok, r && r.description);
  if (r && r.ok) await db.setSetting("webhook_mark", mark);
}

// ------------------------------------------------------------------ API
function subInfo(db, u) {
  const tier = db.tier(u);
  return { active: tier !== null, tier, expires_at: u.sub_until, pro_expires_at: u.pro_until, plan: u.plan };
}
const bearer = (req) => { const h = req.headers.get("authorization") || ""; return h.startsWith("Bearer ") ? h.slice(7) : ""; };

async function api(req, env, ctx, path) {
  const db = new Db(env);
  if (path === "/api/ping") return json({ ok: true });
  if (req.method !== "POST") return json({ ok: false }, 405);
  if (path === "/api/login") {
    const j = await req.json().catch(() => ({}));
    const username = String(j.username || "").trim(), password = String(j.password || "");
    const device = String(j.device_id || "").trim().slice(0, 128);
    if (device.length < 16) return json({ ok: false, error: "old_app" }, 426);
    const keys = [`ip:${req.headers.get("cf-connecting-ip") || "?"}`, `u:${username.toLowerCase()}`];
    for (const k of keys) if (await db.tooMany(k)) return json({ ok: false, error: "too_many_attempts" }, 429);
    const user = username ? await db.userByName(username) : null;
    if (!user || !(await verifyPw(user.pw_hash, password))) {
      for (const k of keys) await db.addAttempt(k);
      return json({ ok: false, error: user && !String(user.pw_hash).startsWith("pbkdf2_sha256$") ? "password_reset_required" : "bad_credentials" }, 401);
    }
    if (user.banned) return json({ ok: false, error: "banned" }, 403);
    for (const k of keys) await db.clearAttempts(k);
    if (!(await db.bindDevice(user.id, device))) {
      const bot = new Bot(env, db);
      ctx.waitUntil((async () => {
        for (const a of await bot.allAdmins())
          await tgCall(env, "sendMessage", { chat_id: a, parse_mode: "HTML", text: `⚠️ <b>${user.username}</b> boshqa kompyuterdan kirishga urindi (rad etildi).\nAgar kompyuterini almashtirgan bo'lsa: <code>/reset_device ${user.username}</code>` });
      })());
      return json({ ok: false, error: "device_limit" }, 403);
    }
    const token = await db.createSession(user.id, device);
    return json({ ok: true, token, username: user.username, ...subInfo(db, user) });
  }
  if (path === "/api/check") {
    const user = await db.userByToken(bearer(req), req.headers.get("x-device-id") || "");
    if (!user) return json({ allowed: false, reason: "invalid_token" }, 401);
    if (user.banned) return json({ allowed: false, reason: "banned" }, 403);
    const sub = subInfo(db, user);
    if (!sub.active) return json({ allowed: false, reason: "expired", username: user.username, ...sub });
    return json({ allowed: true, username: user.username, ...sub });
  }
  if (path === "/api/logout") { await db.deleteSession(bearer(req)); return json({ ok: true }); }
  return json({ ok: false }, 404);
}

export default {
  async fetch(req, env, ctx) {
    const url = new URL(req.url);
    const path = url.pathname;
    if (path.startsWith("/api/")) return api(req, env, ctx, path);
    if (path.startsWith("/tg/") && req.method === "POST") {
      if (!safeEq(path.slice(4), env.WEBHOOK_SECRET || "")) return new Response("", { status: 404 });
      if (!safeEq(req.headers.get("x-telegram-bot-api-secret-token") || "", env.WEBHOOK_SECRET || "")) return new Response("", { status: 403 });
      const update = await req.json().catch(() => ({}));
      const db = new Db(env);
      const bot = new Bot(env, db);
      let reply = null;
      try { reply = await bot.handleWebhook(update); } catch (e) { console.log("bot xatosi:", redact(e?.stack || e, env)); }
      if (bot.startPump) ctx.waitUntil(pump(env, db, 25));
      return reply ? json(reply) : new Response("ok");
    }
    if (path === "/setup" && req.method === "POST") {
      // bir martalik: webhook'ni o'rnatish (WEBHOOK_SECRET bilan himoyalangan)
      if (!safeEq(req.headers.get("x-setup-secret") || "", env.WEBHOOK_SECRET || "")) return new Response("", { status: 403 });
      const r = await tgCall(env, "setWebhook", { url: `${url.origin}/tg/${env.WEBHOOK_SECRET}`, secret_token: env.WEBHOOK_SECRET, allowed_updates: ["message", "callback_query"] });
      return json(r);
    }
    ctx.waitUntil(ensureWebhook(env, new Db(env)).catch((e) => console.log("webhook xato:", redact(e, env))));
    return new Response("Dublix", { status: 200 });
  },
  async scheduled(event, env, ctx) {
    const db = new Db(env);
    ctx.waitUntil((async () => { await ensureWebhook(env, db); await pump(env, db, 200); })());
  },
};

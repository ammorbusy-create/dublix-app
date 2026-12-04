// Mahalliy sinov: soxta Telegram + wrangler dev. Ishga tushirish: node test/e2e.mjs
import http from "node:http";
import { spawn, execSync } from "node:child_process";
import assert from "node:assert/strict";

const sent = [];
const tg = http.createServer((req, res) => {
  let b = ""; req.on("data", (c) => (b += c)); req.on("end", () => {
    const method = req.url.split("/").pop();
    sent.push({ method, ...JSON.parse(b || "{}") });
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify({ ok: true, result: { message_id: 1 } }));
  });
}).listen(9999);

execSync("rm -rf .wrangler/state && npx wrangler d1 execute dublix --local --file schema.sql", { stdio: "ignore" });
const dev = spawn("npx", ["wrangler", "dev", "--local", "--port", "8799", "--test-scheduled"], { stdio: ["ignore", "pipe", "pipe"], detached: true });
let log = ""; dev.stdout.on("data", (d) => (log += d)); dev.stderr.on("data", (d) => (log += d));
const B = "http://127.0.0.1:8799";
for (let i = 0; i < 60; i++) { try { await fetch(B + "/api/ping"); break; } catch { await new Promise((r) => setTimeout(r, 500)); } }

let mid = 1;
async function upd(from, text, extra = {}) {
  sent.length = 0;
  const r = await fetch(`${B}/tg/testsecret`, { method: "POST", headers: { "x-telegram-bot-api-secret-token": "testsecret", "content-type": "application/json" },
    body: JSON.stringify({ message: { message_id: mid++, from: { id: from, username: "u" + from }, chat: { id: from, type: "private" }, text, ...extra } }) });
  const body = await r.text();
  const all = [...sent];
  if (body.startsWith("{")) all.push(JSON.parse(body));
  return all;
}
async function cb(from, data, message_id = 5) {
  sent.length = 0;
  const r = await fetch(`${B}/tg/testsecret`, { method: "POST", headers: { "x-telegram-bot-api-secret-token": "testsecret", "content-type": "application/json" },
    body: JSON.stringify({ callback_query: { id: "c", from: { id: from }, data, message: { message_id, chat: { id: from } } } }) });
  const body = await r.text();
  const all = [...sent];
  if (body.startsWith("{")) all.push(JSON.parse(body));
  return all;
}
const texts = (a) => a.filter((m) => m.text || m.caption).map((m) => m.text || m.caption).join("\n---\n");
const api = (p, body, h = {}) => fetch(B + p, { method: "POST", headers: { "content-type": "application/json", ...h }, body: JSON.stringify(body) });

const step = (s) => console.log("•", s);
try {
  // xavfsizlik
  step("xavfsizlik");
  assert.equal((await fetch(`${B}/tg/wrong`, { method: "POST", body: "{}" })).status, 404);
  assert.equal((await fetch(`${B}/tg/testsecret`, { method: "POST", body: "{}" })).status, 403);

  // til -> ro'yxat
  step("til -> ro'yxat");
  let r = await upd(42, "/start");
  assert.match(texts(r), /tilni|язык/i);
  r = await cb(42, "lang:uz");
  assert.ok(r.some((m) => m.reply_markup?.keyboard));
  r = await upd(42, "📝 Ro'yxatdan o'tish");
  if (!/username/i.test(texts(r))) { const d = (await import("../src/data.js")).default; r = await upd(42, d.T.uz.btn_reg); }
  assert.match(texts(r), /username/i);
  r = await upd(42, "a!");
  assert.match(texts(r), /❌|noto/i);
  r = await upd(42, "testuser");
  r = await upd(42, "secret123");
  assert.ok(r.some((m) => m.method === "deleteMessage"));
  assert.match(texts(r), /testuser/);

  // login
  step("login");
  let j = await (await api("/api/login", { username: "testuser", password: "secret123", device_id: "short" })).json();
  assert.equal(j.error, "old_app");
  let res = await api("/api/login", { username: "testuser", password: "bad", device_id: "D".repeat(32) });
  assert.equal(res.status, 401);
  j = await (await api("/api/login", { username: "TestUser", password: "secret123", device_id: "D".repeat(32) })).json();
  assert.equal(j.ok, true); assert.equal(j.active, false);
  const token = j.token;
  j = await (await api("/api/check", {}, { authorization: "Bearer " + token, "x-device-id": "D".repeat(32) })).json();
  assert.equal(j.allowed, false); assert.equal(j.reason, "expired");
  res = await api("/api/check", {}, { authorization: "Bearer " + token, "x-device-id": "E".repeat(32) });
  assert.equal(res.status, 401);
  // boshqa kompyuter
  step("boshqa kompyuter");
  res = await api("/api/login", { username: "testuser", password: "secret123", device_id: "E".repeat(32) });
  assert.equal(res.status, 403); assert.equal((await res.json()).error, "device_limit");

  // to'lov
  step("to'lov");
  const d = (await import("../src/data.js")).default;
  r = await upd(42, d.T.uz.btn_buy);
  assert.ok(r.some((m) => m.reply_markup?.inline_keyboard?.length === 5));
  r = await cb(42, "plan:week");
  assert.match(texts(r), /20 000/);
  r = await upd(42, "", { photo: [{ file_id: "small" }, { file_id: "big" }] });
  const toAdmin = r.find((m) => m.method === "sendPhoto");
  assert.equal(toAdmin.chat_id, 1000); assert.equal(toAdmin.photo, "big");
  const pid = toAdmin.reply_markup.inline_keyboard[0][0].callback_data;
  assert.equal((await cb(42, pid)).filter((m) => m.method === "editMessageCaption").length, 0); // admin emas
  r = await cb(1000, pid);
  assert.ok(r.some((m) => m.method === "editMessageCaption" && /TASDIQLANDI/.test(m.caption)));
  assert.ok(r.some((m) => m.chat_id === 42 && /✅/.test(m.text || "")));
  assert.match(texts(await cb(1000, pid)), /allaqachon/);
  j = await (await api("/api/check", {}, { authorization: "Bearer " + token, "x-device-id": "D".repeat(32) })).json();
  assert.equal(j.allowed, true); assert.equal(j.tier, "pro");

  // bepul sinov
  step("bepul sinov");
  await upd(77, "/start"); await cb(77, "lang:uz"); await upd(77, d.T.uz.btn_reg); await upd(77, "trialuser"); await upd(77, "secret123");
  r = await upd(77, d.T.uz.btn_buy);
  const tb = r.flatMap((m) => m.reply_markup?.inline_keyboard || []).flat().find((b) => b.callback_data === "trial");
  assert.ok(tb);
  r = await cb(77, "trial");
  const tAdm = r.find((m) => m.chat_id === 1000 && /Bepul sinov so'rovi/.test(m.text || ""));
  assert.ok(tAdm); assert.match(texts(r), /adminga yuborildi/);
  assert.match(texts(await cb(77, "trial")), /bir marta/);
  r = await cb(1000, tAdm.reply_markup.inline_keyboard[0][0].callback_data);
  assert.ok(r.some((m) => m.method === "editMessageText" && /TASDIQLANDI/.test(m.text)));
  j = await (await api("/api/login", { username: "trialuser", password: "secret123", device_id: "T".repeat(32) })).json();
  assert.equal(j.ok, true); assert.equal(j.active, true);
  assert.ok(j.expires_at - Date.now() / 1000 < 86400 + 60 && j.expires_at - Date.now() / 1000 > 86400 - 60);
  assert.match(texts(await cb(77, "trial")), /bir marta/);

  // admin: narx, grant, reset_device, user
  step("admin: narx, grant, reset_device, user");
  await upd(1000, "/start"); await cb(1000, "lang:uz");
  r = await cb(1000, "adm:price_week");
  r = await upd(1000, "25 000");
  assert.match(texts(r), /25 000/);
  r = await upd(1000, "/grant testuser 3");
  assert.match(texts(r), /obuna .* gacha/);
  r = await upd(1000, "/reset_device testuser");
  assert.ok(r.some((m) => m.chat_id === 42));
  j = await (await api("/api/check", {}, { authorization: "Bearer " + token, "x-device-id": "D".repeat(32) })).json();
  assert.equal(j.allowed, false);
  res = await api("/api/login", { username: "testuser", password: "secret123", device_id: "E".repeat(32) });
  assert.equal(res.status, 200);
  r = await upd(1000, "/user testuser");
  assert.match(texts(r), /gacha/);
  r = await upd(42, "/grant testuser 3"); // oddiy foydalanuvchi
  assert.doesNotMatch(texts(r), /obuna .* gacha/);

  // parolni yangilash
  step("parolni yangilash");
  r = await upd(42, "/password"); r = await upd(42, "newpass77");
  assert.match(texts(r), /yangilandi/);
  res = await api("/api/login", { username: "testuser", password: "newpass77", device_id: "E".repeat(32) });
  assert.equal(res.status, 200);

  // xabar tarqatish
  step("xabar tarqatish");
  for (const u of [50, 51, 52]) await upd(u, "/start");
  r = await cb(1000, "adm_bc");
  r = await upd(1000, "Yangilik!");
  const go = r.flatMap((m) => m.reply_markup?.inline_keyboard?.[0] || []).find((b) => b.callback_data?.startsWith("bc_go:"));
  assert.ok(go);
  sent.length = 0;
  await cb(1000, go.callback_data);
  await new Promise((r) => setTimeout(r, 1500));
  await fetch(B + "/__scheduled?cron=*+*+*+*+*");
  await new Promise((r) => setTimeout(r, 1500));
  const copies = sent.filter((m) => m.method === "copyMessage").map((m) => m.chat_id);
  for (const u of [42, 50, 51, 52, 1000]) assert.ok(copies.includes(u), "copy " + u);
  assert.ok(sent.some((m) => /Tarqatish tugadi/.test(m.text || "")));
  const wh = sent.filter((m) => m.method === "setWebhook");
  assert.equal(wh.length, 1); assert.equal(wh[0].secret_token, "testsecret");
  sent.length = 0; await fetch(B + "/__scheduled?cron=*+*+*+*+*"); await new Promise((r) => setTimeout(r, 800));
  assert.equal(sent.filter((m) => m.method === "setWebhook").length, 0); // ikkinchi marta qayta o'rnatmaydi

  // ban
  step("ban");
  await upd(1000, "/ban testuser");
  res = await api("/api/login", { username: "testuser", password: "newpass77", device_id: "E".repeat(32) });
  assert.equal(res.status, 403);
  assert.equal(JSON.stringify(sent).includes("123:TEST"), false);
  console.log("HAMMASI O'TDI ✅");
} catch (e) {
  console.error(e); console.error(log.slice(-3000)); process.exitCode = 1;
} finally { try { process.kill(-dev.pid, "SIGTERM"); } catch {} tg.close(); setTimeout(() => process.exit(), 500); }

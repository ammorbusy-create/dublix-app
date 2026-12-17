import { DICT } from "./i18n.js";

const T = window.__TAURI__;
const invoke = (cmd, args) => T.core.invoke(cmd, args);
const fileSrc = (p) => T.core.convertFileSrc(p);

// ------------------------------------------------------------------ holat
const S = {
  lang: localStorage.getItem("lang") || "uz",
  theme: localStorage.getItem("theme") || "light",
  auth: null, info: { bot_url: "#" },
  route: "projects", projectId: null,
  langs: [], voices: {}, tryVoice: {}, models: null, dl: {}, bench: {}, news: [], plans: null,
  draft: { kind: "file", file: null, url: "", name: "", lang: localStorage.getItem("dubLang") || "uz",
    keepBg: localStorage.getItem("keepBg") !== "0",
    tts: ["edge", "chatterbox", "silero", "kokoro", "upload"].includes(localStorage.getItem("tts2")) ? localStorage.getItem("tts2") : "edge",
    vc: localStorage.getItem("vc") === "chatterbox-vc" ? "chatterbox-vc" : "none",
    diarize: localStorage.getItem("diarize") === "1", speakersN: Number(localStorage.getItem("speakersN") || 0),
    // qo'lda audio turi: "single" (bitta ovoz) | "split" (har gapiruvchiga alohida audio) | "clone" (bitta ovoz + klon)
    upMode: ["single", "split", "clone"].includes(localStorage.getItem("upMode")) ? localStorage.getItem("upMode") : "single" },
  live: {}, running: null,
};
const t = (k) => (DICT[S.lang] && DICT[S.lang][k]) || DICT.en[k] || k;
const errText = (e) => {
  const s = String(e && e.message ? e.message : e);
  if (s.startsWith("SUB_")) return t("sub_expired_t");
  if (s.startsWith("LINE_")) {
    const [code, a, b] = s.split(":");
    return (DICT[S.lang]["E_" + code] || s).replace("{a}", a || "").replace("{b}", b || "");
  }
  if (s.startsWith("NETWORK")) return t("E_NETWORK");
  if (s.startsWith("BUSY")) return busyText(s);
  const m = /^(MODEL_MISSING|LANG_NOT_SUPPORTED|EDGE_HTTP):?([a-z0-9_-]*)/.exec(s);
  if (m) return t("E_" + m[1]).replace("{m}", modelName(m[2]));
  return DICT[S.lang]["E_" + s] || s;
};
const modelName = (id) => (id === "whisper" ? t("whisper_t") : id ? t("mname_" + id) : "");
/** "BUSY:model:<id>" | "BUSY:project:<id>" | "BUSY:bench" | "BUSY:srt:<id>" -> aniq matn */
function busyText(s) {
  const [, kind, id] = String(s).split(":");
  const proj = id && (S.projects || []).find((x) => x.id === id);
  if (kind === "model") return t("E_BUSY_MODEL").replace("{m}", modelName(id));
  if (kind === "bench") return t("E_BUSY_BENCH");
  if (kind === "srt") return t("E_BUSY_SRT");
  if (kind === "project") return t("E_BUSY_PROJECT").replace("{p}", proj ? proj.name : "");
  return t("E_BUSY");
}
document.documentElement.dataset.theme = S.theme;
// ------------------------------------------------------------------ DOM yordamchilari
function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue;
    if (k === "class") el.className = v;
    else if (k.startsWith("on")) el.addEventListener(k.slice(2).toLowerCase(), v);
    else if (k === "html") el.innerHTML = v;
    else el.setAttribute(k, v === true ? "" : v);
  }
  for (const c of kids.flat(9)) if (c != null && c !== false) el.append(c.nodeType ? c : document.createTextNode(String(c)));
  return el;
}
const svg = (d, size = 18) => { const s = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  s.setAttribute("viewBox", "0 0 24 24"); s.setAttribute("width", size); s.setAttribute("height", size);
  s.setAttribute("fill", "none"); s.setAttribute("stroke", "currentColor"); s.setAttribute("stroke-width", "1.8");
  s.setAttribute("stroke-linecap", "round"); s.setAttribute("stroke-linejoin", "round"); s.innerHTML = d; return s; };
const I = {
  folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>',
  upload: '<path d="M12 16V4M7 9l5-5 5 5M4 20h16"/>',
  link: '<path d="M10 14a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-1 1"/><path d="M14 10a5 5 0 0 0-7 0l-3 3a5 5 0 0 0 7 7l1-1"/>',
  play: '<path d="M7 4v16l13-8z" fill="currentColor"/>',
  pause: '<path d="M7 4h4v16H7zM13 4h4v16h-4z" fill="currentColor"/>',
  back: '<path d="M15 18l-6-6 6-6"/>',
  film: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 4v16M17 4v16M3 9h4M3 15h4M17 9h4M17 15h4"/>',
  x: '<path d="M18 6 6 18M6 6l12 12"/>',
  logout: '<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9"/>',
  news: '<path d="M4 4h13v16H6a2 2 0 0 1-2-2z"/><path d="M17 8h3v10a2 2 0 0 1-2 2"/><path d="M8 8h5M8 12h5M8 16h3"/>',
  help: '<circle cx="12" cy="12" r="9"/><path d="M9.5 9a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .9-1 1.6V14M12 17h.01"/>',
  tag: '<path d="M3 12V4h8l10 10-8 8z"/><circle cx="7.5" cy="8.5" r="1.5"/>',
  cpu: '<rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/>',
};
const LOGO = '<svg viewBox="0 0 1024 1024"><path fill-rule="evenodd" d="M296 260 H476 A252 252 0 0 1 476 764 H296 Z M386 350 H476 A162 162 0 0 1 476 674 H386 Z"/></svg>';
const logo = () => h("div", { class: "logo" }, h("div", { class: "logo-mark", html: LOGO }), "Dublix");

function toast(msg, bad) {
  const el = h("div", { class: "toast" + (bad ? " bad" : "") }, msg);
  document.getElementById("toast").append(el);
  setTimeout(() => el.remove(), 4200);
}
function modal({ title, text, actions }) {
  const bg = h("div", { class: "modal-bg", onclick: (e) => e.target === bg && bg.remove() });
  bg.append(h("div", { class: "modal" }, h("h3", {}, title), h("p", {}, text),
    h("div", { class: "row" }, actions.map((a) => h("button", { class: "btn " + (a.cls || ""), onclick: () => { bg.remove(); a.fn && a.fn(); } }, a.label)))));
  document.body.append(bg);
}
const openUrl = (u) => invoke("open_url", { url: u }).catch((x) => toast(errText(x), true));
const fmtDate = (ts) => { const d = new Date(ts * 1000); return `${String(d.getDate()).padStart(2, "0")}.${String(d.getMonth() + 1).padStart(2, "0")}.${d.getFullYear()}`; };
const fmtTime = (ms) => { const s = Math.round(ms / 1000); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };
const langName = (code) => (S.langs.find((l) => l.code === code) || { name: code }).name;

/** Loyiha logi ilovaning o'zida: oxirgi qatorlar, nusxalash va faylni ochish. */
async function logModal(id) {
  let txt = "";
  try { txt = await invoke("read_log", { id }); } catch (x) { return toast(errText(x), true); }
  const bg = h("div", { class: "modal-bg", onclick: (e) => e.target === bg && bg.remove() });
  const pre = h("pre", { class: "log-view" }, txt || t("log_empty"));
  bg.append(h("div", { class: "modal", style: "max-width:820px;width:92vw" }, h("h3", {}, t("log")), pre,
    h("div", { class: "row" },
      h("button", { class: "btn", onclick: () => bg.remove() }, t("close")),
      txt && h("button", { class: "btn", onclick: () => invoke("open_log", { id }).catch((x) => toast(errText(x), true)) }, t("log_open")),
      txt && h("button", { class: "btn primary", onclick: async () => { try { await navigator.clipboard.writeText(txt); toast("✓ " + t("copied")); } catch { toast(t("copy_fail"), true); } } }, t("copy")))));
  document.body.append(bg);
  pre.scrollTop = pre.scrollHeight;
}

function subExpiredModal() {
  modal({ title: t("sub_expired_t"), text: t("sub_expired_d"),
    actions: [{ label: t("close") }, { label: t("open_bot"), cls: "primary", fn: () => openUrl(S.info.bot_url) }] });
}

// ------------------------------------------------------------------ render
const root = document.getElementById("root");
function render() {
  document.documentElement.lang = S.lang;
  root.replaceChildren(S.auth && S.auth.logged_in ? shell() : authPage());
}

function langPills() {
  return h("div", { class: "row" }, ["uz", "ru", "en"].map((l) =>
    h("button", { class: "lang-pill" + (S.lang === l ? " on" : ""), onclick: () => { S.lang = l; localStorage.setItem("lang", l); render(); } }, l.toUpperCase())));
}

// ---------- kirish sahifasi
function authPage() {
  const err = h("div", { class: "err" });
  const u = h("input", { class: "input", autocomplete: "username", spellcheck: "false" });
  const p = h("input", { class: "input", type: "password", autocomplete: "current-password" });
  const btn = h("button", { class: "btn primary lg block", type: "submit" }, t("sign_in"));
  const form = h("form", { onsubmit: async (e) => {
    e.preventDefault(); err.textContent = "";
    if (!u.value.trim() || !p.value) return;
    btn.disabled = true;
    try { S.auth = await invoke("login", { username: u.value, password: p.value }); S.route = "projects"; render(); loadNews().then(render); }
    catch (x) { err.textContent = errText(x); }
    finally { btn.disabled = false; }
  } },
    h("div", { class: "field" }, h("label", {}, t("username")), u),
    h("div", { class: "field" }, h("label", {}, t("password")), p),
    err, btn);
  setTimeout(() => u.focus(), 50);
  return h("div", { class: "auth" },
    h("div", { class: "auth-side" }, logo(),
      h("div", {}, h("h1", {}, t("tagline")), h("p", {}, t("tagline2"))),
      h("div", { class: "auth-feat" }, ["f1", "f2", "f3"].map((k, i) => h("div", {}, h("b", {}, i + 1), t(k))))),
    h("div", { class: "auth-main" }, h("div", { class: "corner" }, langPills()),
      h("div", { class: "auth-card" }, h("h2", {}, t("login_title")), h("p", { class: "sub" }, t("login_sub")), form,
        h("div", { class: "divider" }, t("or")),
        h("button", { class: "btn lg block", onclick: () => openUrl(S.info.bot_url) }, t("create_account")),
        h("p", { class: "hint", style: "text-align:center;margin-top:12px" }, t("no_account")))));
}

// ---------- asosiy oyna
function shell() {
  const nav = (route, icon, label) => h("button", { class: "nav" + (S.route === route ? " active" : ""), onclick: () => go(route) }, svg(I[icon]), label);
  const sub = S.auth.sub;
  let subCard;
  if (S.auth.offline) subCard = h("div", { class: "sub-card" }, h("div", { class: "t" }, t("sub")), h("div", { class: "v" }, h("span", { class: "dot warn" }), t("offline")));
  else if (sub && sub.allowed) subCard = h("div", { class: "sub-card" }, h("div", { class: "t" }, t("sub")),
    h("div", { class: "v" }, h("span", { class: "dot ok" }), sub.plan === "trial" ? t("sub_trial") : t("sub_active")),
    h("div", { class: "small muted" }, S.lang === "ru" || S.lang === "en" ? `${t("sub_until")} ${fmtDate(sub.expires_at)}` : `${fmtDate(sub.expires_at)} ${t("sub_until")}`),
    h("button", { class: "btn sm block", style: "margin-top:10px", onclick: () => go("plans") }, t("sub_extend")));
  else subCard = h("div", { class: "sub-card" }, h("div", { class: "t" }, t("sub")), h("div", { class: "v" }, h("span", { class: "dot bad" }), t("sub_none")),
    h("button", { class: "btn primary sm block", style: "margin-top:10px", onclick: () => go("plans") }, t("sub_buy")));
  const name = (sub && sub.username) || S.auth.username || "";
  return h("div", { class: "shell" },
    h("aside", { class: "side" }, logo(),
      nav("new", "plus", t("nav_new")), nav("projects", "folder", t("nav_projects")),
      h("button", { class: "nav" + (S.route === "news" ? " active" : ""), onclick: () => go("news") }, svg(I.news), t("nav_news"),
        unreadNews() > 0 && h("span", { class: "nav-badge" }, unreadNews())),
      nav("plans", "tag", t("nav_plans")), nav("support", "help", t("nav_support")), nav("settings", "gear", t("nav_settings")),
      h("div", { class: "side-bottom" }, subCard,
        h("div", { class: "user-row" }, h("div", { class: "avatar" }, name.slice(0, 1)), h("div", { class: "n" }, name),
          h("button", { class: "btn ghost icon-btn", title: t("logout"), onclick: doLogout }, svg(I.logout, 16))))),
    h("main", { class: "main", id: "main" }, page()));
}
function go(route, id) { S.route = route; S.projectId = id || null; S.onDropAudio = null; stopAudio(); render(); }
async function doLogout() {
  await invoke("logout");
  S.auth = { logged_in: false }; S.live = {}; S.voices = {}; S.route = "projects";
  render();
}

function page() {
  if (S.route === "new") return newPage();
  if (S.route === "settings") return settingsPage();
  if (S.route === "news") return newsPage();
  if (S.route === "plans") return plansPage();
  if (S.route === "support") return supportPage();
  if (S.route === "project") return projectPage();
  return projectsPage();
}
const head = (title, sub, right) => h("div", { class: "page-head" }, h("div", {}, h("h1", {}, title), sub && h("p", {}, sub)), right);

// ---------- loyihalar
function statusBadge(st) { return h("span", { class: "badge " + st }, t("status_" + st)); }
function projectsPage() {
  const wrap = h("div", { class: "page" }, head(t("projects_title"), t("projects_sub"),
    h("button", { class: "btn primary", onclick: () => go("new") }, svg(I.plus, 16), t("nav_new"))));
  const body = h("div", {}); wrap.append(body);
  invoke("list_projects").then((list) => {
    S.projects = list;
    if (!list.length) {
      body.append(h("div", { class: "empty" }, h("div", { class: "big" }, svg(I.film, 24)), h("h3", {}, t("empty_title")), h("p", {}, t("empty_sub")),
        h("button", { class: "btn primary", onclick: () => go("new") }, svg(I.plus, 16), t("nav_new"))));
      return;
    }
    body.append(h("div", { class: "plist" },
      h("div", { class: "plist-head" }, h("div", {}, t("col_name")), h("div", {}, t("col_lang")), h("div", {}, t("col_status")), h("div", {}, t("col_date"))),
      list.map((p) => {
        const live = S.live[p.id];
        const st = live && live.status ? live.status : p.status;
        const prog = live ? live.progress : p.progress;
        return h("div", { class: "pitem", onclick: () => go("project", p.id) },
          h("div", { style: "min-width:0" }, h("div", { class: "nm" }, p.name), h("div", { class: "meta" }, p.duration_ms ? fmtTime(p.duration_ms) : (p.source_kind === "url" ? p.source : ""))),
          h("div", { class: "muted" }, langName(p.target_lang)),
          h("div", {}, st === "running" ? h("div", {}, h("div", { class: "small", style: "margin-bottom:6px" }, Math.round(prog * 100) + "%"), h("div", { class: "bar" }, h("i", { style: `width:${prog * 100}%` }))) : statusBadge(st)),
          h("div", { class: "muted small" }, fmtDate(p.created_at)));
      })));
  });
  return wrap;
}

// ---------- yangi loyiha
const STYLE = {
  uz: { bright: "Yorqin", upbeat: "Quvnoq", informative: "Ma’lumotli", firm: "Qat’iy", excitable: "Hayajonli", youthful: "Yoshlarcha", breezy: "Yengil",
    easygoing: "Bosiq", breathy: "Mayin", clear: "Aniq", smooth: "Silliq", gravelly: "Xirildoq", soft: "Yumshoq", even: "Bir tekis", mature: "Yetuk",
    forward: "Dadil", friendly: "Do‘stona", casual: "Erkin", gentle: "Nozik", lively: "Jonli", knowledgeable: "Bilimdon", warm: "Iliq" },
  ru: { bright: "Яркий", upbeat: "Бодрый", informative: "Информативный", firm: "Уверенный", excitable: "Эмоциональный", youthful: "Молодой", breezy: "Лёгкий",
    easygoing: "Спокойный", breathy: "Мягкий", clear: "Чёткий", smooth: "Плавный", gravelly: "Хрипловатый", soft: "Нежный", even: "Ровный", mature: "Зрелый",
    forward: "Напористый", friendly: "Дружелюбный", casual: "Непринуждённый", gentle: "Деликатный", lively: "Живой", knowledgeable: "Экспертный", warm: "Тёплый" },
  en: { easygoing: "Easy-going" },
};
const styleName = (s) => (STYLE[S.lang] && STYLE[S.lang][s]) || (STYLE.en[s] || (s ? s[0].toUpperCase() + s.slice(1) : ""));

let audio = null, playing = null;
function stopAudio() { if (audio) { audio.pause(); audio = null; playing = null; document.querySelectorAll(".play").forEach((b) => b.replaceChildren(svg(I.play))); } }
/** ▶ tugmasi: `getPath` — ijro etiladigan fayl yo'lini qaytaradi (kerak bo'lsa yaratadi). */
function playButton(key, getPath) {
  const btn = h("button", { class: "play", title: "▶", onclick: async (e) => {
    e.stopPropagation();
    if (playing === key && audio) { stopAudio(); return; }
    stopAudio();
    btn.replaceChildren(h("div", { class: "spin" }));
    try {
      const path = await getPath();
      audio = new Audio(fileSrc(path)); playing = key;
      audio.onended = () => { btn.replaceChildren(svg(I.play)); playing = null; };
      await audio.play(); btn.replaceChildren(svg(I.pause));
    } catch (x) { btn.replaceChildren(svg(I.play)); toast(errText(x), true); }
  } }, svg(I.play));
  return btn;
}
const voiceSub = (v) => [v.gender === "f" ? t("female") : v.gender === "m" ? t("male") : null, styleName(v.style)].filter(Boolean).join(" · ");

/** Ovozlar ro'yxati (model + til bo'yicha keshlanadi). */
function loadVoices(engine, lang) {
  const key = engine + ":" + lang;
  const c = S.voices[key];
  if (c && (c.list || c.loading)) return c.loading || Promise.resolve();
  const e = (S.voices[key] = { loading: null, list: null, err: null });
  e.loading = invoke("list_voices", { engine, lang }).then((v) => { e.list = v; }).catch((x) => { e.err = x; }).finally(() => { e.loading = null; });
  return e.loading;
}
const voiceLabel = (engine, v) => engine === "chatterbox" ? t(v.id === "clone" ? "voice_clone" : "voice_default") : [v.name, voiceSub(v)].filter(Boolean).join(" · ");

function handleStartError(x) {
  const s = String(x);
  if (s.startsWith("SUB_")) subExpiredModal();
  else if (s === "SESSION_EXPIRED") { S.auth = { logged_in: false }; render(); toast(t("E_SESSION_EXPIRED"), true); }
  else if (s.startsWith("BUSY")) {
    const [, kind, id] = s.split(":");
    const act = kind === "model" || kind === "bench" ? { label: t("open_models"), cls: "primary", fn: () => go("settings") }
      : kind === "project" || kind === "srt" ? { label: t("open_project"), cls: "primary", fn: () => go("project", id) } : null;
    modal({ title: t("busy_t"), text: busyText(s), actions: [{ label: t("close") }].concat(act ? [act] : []) });
  }
  else if (s.startsWith("MODEL_MISSING:")) modal({ title: t("model_missing_t"), text: t("model_missing_d").replace("{m}", modelName(s.split(":")[1])),
    actions: [{ label: t("close") }, { label: t("open_models"), cls: "primary", fn: () => go("settings") }] });
  else toast(errText(x), true);
}

/** Modellar holati (Sozlamalar va yangi loyiha sahifasi uchun). */
async function loadModels(force) {
  if (S.models && !force) return S.models;
  if (!S._mLoading) S._mLoading = invoke("models_status").then((m) => { S.models = m; return m; }).finally(() => { S._mLoading = null; });
  return S._mLoading;
}
const mInfo = (id) => ((S.models && S.models.models) || []).find((m) => m.id === id) || {};
const STT_IDS = ["whisper-f16", "whisper-q8", "whisper"]; // eng kuchlisi birinchi
/** "whisper" — SRT talabi: 3 variantdan istalgani yetadi */
const installed = (id) => !id || (id === "whisper" ? STT_IDS.some((x) => !!mInfo(x).installed) : !!mInfo(id).installed);
/** ishlatiladigan SRT varianti (o'rnatilganlarning eng kuchlisi) */
const sttId = () => STT_IDS.find((x) => mInfo(x).installed) || "whisper";
const fmtDur = (min) => min < 60 ? `${Math.max(1, Math.round(min))} ${t("minutes")}` : `${(min / 60).toFixed(min < 600 ? 1 : 0)} ${S.lang === "ru" ? "ч" : S.lang === "en" ? "h" : "soat"}`;
/** Model tezligi: o'lchangan bo'lsa o'sha, bo'lmasa taxminiy (GPU bor-yo'qligiga qarab). */
function rtfOf(id) {
  const m = mInfo(id);
  if (m.bench && m.bench.rtf) return { v: m.bench.rtf, measured: true };
  const gpu = S.models && (S.models.device === "cuda" || S.models.device === "mps" || S.models.gpu === "nvidia" || S.models.gpu === "apple");
  return { v: gpu ? m.rtf_gpu : m.rtf_cpu, measured: false };
}
/** Qo'lda audioda klon «Bitta ovoz + klon» tanlovidan keladi; boshqa ovozlarda — STS tanlovidan */
const effVc = (d) => d.tts === "upload" ? (d.upMode === "clone" ? "chatterbox-vc" : "none") : d.vc;
/** TTS uchun kerakli model */
const ttsModel = (tts) => tts === "chatterbox" ? "chatterbox-multi" : (tts === "silero" || tts === "kokoro") ? tts : "";
const ttsNeed = (tts, lang) => { const m = ttsModel(tts, lang); return m ? ["engine", m] : []; };
/** Tanlangan sozlamalar bo'yicha 1 soatlik video uchun taxminiy vaqt (daqiqa). Nutq ~75% deb olinadi. */
function estimate(d) {
  if (!S.models) return null;
  const sep = ((S.models.bench || {}).separator || {}).rtf;
  const parts = [];
  let measured = true;
  const add = (id, minutes) => { const r = rtfOf(id); if (!r.measured) measured = false; parts.push(r.v * minutes); };
  add(sttId(), 60 + 45);                       // asl video + TTS'ni qayta SRT
  if (d.diarize) add("diarization", 60);
  if (d.tts === "edge") add("edge", 45);
  if (ttsModel(d.tts, d.lang)) add(ttsModel(d.tts, d.lang), 45);
  if (effVc(d) !== "none") add("chatterbox-vc", 45);
  if (d.keepBg) parts.push((sep || 0.15) * 60);
  parts.push(6);                                  // video yig'ish
  return { minutes: parts.reduce((a, b) => a + b, 0), measured };
}

function newPage() {
  const d = S.draft;
  const wrap = h("div", { class: "page" }, head(t("new_title"), t("new_sub")));

  // manba
  const srcBody = h("div", {});
  const drawSrc = () => {
    srcBody.replaceChildren();
    if (d.kind === "file") {
      if (d.file) srcBody.append(h("div", { class: "file-chip" }, svg(I.film, 20), h("div", { class: "grow nm" }, d.file.split(/[\\/]/).pop()),
        h("button", { class: "btn sm", onclick: pickFile }, t("change"))));
      else srcBody.append(h("div", { class: "drop", id: "drop", onclick: pickFile }, h("div", { class: "ic" }, svg(I.upload, 22)), h("b", {}, t("drop_title")), h("span", { class: "hint" }, t("drop_sub"))));
    } else {
      const inp = h("input", { class: "input", placeholder: t("link_ph"), value: d.url, oninput: (e) => (d.url = e.target.value.trim()) });
      srcBody.append(inp, h("div", { class: "hint", style: "margin-top:6px" }, t("link_hint")));
    }
  };
  const seg = h("div", { class: "seg" }, [["file", "src_file"], ["url", "src_link"]].map(([k, l]) =>
    h("button", { class: d.kind === k ? "on" : "", onclick: (e) => { d.kind = k; [...seg.children].forEach((b) => b.classList.remove("on")); e.target.classList.add("on"); drawSrc(); } }, t(l))));
  async function pickFile() {
    try {
      const f = await invoke("pick_file", { kind: "video" });
      if (f) { d.file = f; if (!d.name) d.name = f.split(/[\\/]/).pop().replace(/\.[^.]+$/, ""); nameInp.value = d.name; drawSrc(); }
    } catch (x) { toast(errText(x), true); }
  }
  drawSrc();
  const nameInp = h("input", { class: "input", placeholder: t("name_ph"), value: d.name, oninput: (e) => (d.name = e.target.value) });

  // til
  const langSel = h("select", { class: "input", onchange: (e) => { d.lang = e.target.value; localStorage.setItem("dubLang", d.lang); stopAudio(); drawOpts(); } },
    S.langs.map((l) => h("option", { value: l.code, selected: l.code === d.lang }, `${l.name} — ${l.english}`)));

  // sozlamalar: gapiruvchilar, TTS, STS
  const opts = h("div", {});
  const save = (k, ls, v) => { d[k] = v; localStorage.setItem(ls, typeof v === "boolean" ? (v ? "1" : "0") : String(v)); drawOpts(); };
  const missing = (ids) => ids.filter((x) => x && !installed(x));
  const missNote = (ids) => {
    const m = missing(ids);
    if (!m.length || !S.models) return null;
    return h("div", { class: "notice", style: "margin-top:8px" },
      h("div", { class: "grow small" }, t("model_missing_d").replace("{m}", m.map(modelName).join(", "))),
      h("button", { class: "btn sm", onclick: () => go("settings") }, t("open_models")));
  };
  const field = (label, hint, ctl, extra) => h("div", { class: "field" }, h("label", {}, label), ctl, hint && h("div", { class: "hint", style: "margin-top:6px" }, hint), extra);
  const estBox = h("div", { class: "est" });
  function drawOpts() {
    const lang = S.langs.find((l) => l.code === d.lang) || {};
    // bu tilni biladimi (edge va upload — hamma tilda)
    const can = (v) => v === "edge" || v === "upload" || !!lang[v];
    if (!can(d.tts)) d.tts = "edge";
    const ttsSel = h("select", { class: "input", onchange: (e) => save("tts", "tts2", e.target.value) },
      [["edge", "tts_edge"], ["chatterbox", "tts_chatterbox"], ["silero", "tts_silero"], ["kokoro", "tts_kokoro"], ["upload", "tts_upload"]].map(([v, k]) =>
        h("option", { value: v, selected: d.tts === v, disabled: !can(v) },
          t(k) + (!can(v) ? ` (${t("tts_cb_nolang")})` : ""))));
    const vcSel = h("select", { class: "input", onchange: (e) => save("vc", "vc", e.target.value) },
      [["none", "vc_none"], ["chatterbox-vc", "vc_cb"]].map(([v, k]) => h("option", { value: v, selected: d.vc === v }, t(k))));
    const spSel = h("select", { class: "input", style: "max-width:200px", disabled: !d.diarize, onchange: (e) => save("speakersN", "speakersN", Number(e.target.value)) },
      [0, 2, 3, 4, 5, 6, 8].map((n) => h("option", { value: n, selected: d.speakersN === n }, n ? String(n) : t("auto"))));
    const diarSeg = h("div", { class: "seg", style: "margin:0" }, [[true, "keep_bg_yes"], [false, "keep_bg_no"]].map(([v, l]) =>
      h("button", { class: d.diarize === v ? "on" : "", onclick: () => save("diarize", "diarize", v) }, t(l))));
    const upload = d.tts === "upload";
    // "har gapiruvchiga alohida" gapiruvchilarni ajratmasdan ma'nosiz
    if (upload && d.upMode === "split" && !d.diarize) { d.diarize = true; localStorage.setItem("diarize", "1"); }
    const upSel = h("select", { class: "input", onchange: (e) => save("upMode", "upMode", e.target.value) },
      [["single", "up_single"], ["split", "up_split"], ["clone", "up_clone"]].map(([v, k]) => h("option", { value: v, selected: d.upMode === v }, t(k))));
    opts.replaceChildren(...[
      h("div", { class: "row", style: "align-items:flex-start;margin-bottom:14px" },
        h("div", { class: "grow" }, h("b", {}, t("diarize")), h("p", { class: "desc", style: "margin:4px 0 0" }, t("diarize_d"))), diarSeg),
      d.diarize && field(t("speakers_n"), null, spSel, missNote(["diarization"])),
      field(t("tts_engine"), null, ttsSel, missNote(ttsNeed(d.tts, d.lang))),
      upload ? field(t("up_mode"), t("up_" + d.upMode + "_d"), upSel, missNote(d.upMode === "clone" ? ["engine", "chatterbox-vc"] : []))
        : field(t("vc_engine"), t("vc_hint"), vcSel, missNote(d.vc !== "none" ? ["engine", "chatterbox-vc"] : [])),
      missNote(["whisper"])].filter(Boolean));
    const est = estimate(d);
    estBox.replaceChildren(...(est ? [svg(I.cpu, 16), h("span", {}, `${t("est_time")}: `), h("b", {}, "≈ " + fmtDur(est.minutes)),
      h("span", { class: "muted small" }, " · " + (est.measured ? t("est_measured") : t("est_guess") + " — " + t("est_none")))] : []));
  }
  loadModels().then(drawOpts).catch(() => drawOpts());
  drawOpts();

  // fon ovozi
  const bgSeg = h("div", { class: "seg", style: "margin:0" }, [[true, "keep_bg_yes"], [false, "keep_bg_no"]].map(([v, l]) =>
    h("button", { class: d.keepBg === v ? "on" : "", onclick: (e) => { d.keepBg = v; localStorage.setItem("keepBg", v ? "1" : "0"); [...bgSeg.children].forEach((b) => b.classList.remove("on")); e.target.classList.add("on"); drawOpts(); } }, t(l))));

  const startBtn = h("button", { class: "btn primary lg", onclick: start }, t("start"));
  async function start() {
    if (d.kind === "file" ? !d.file : !d.url) return toast(t("select_source"), true);
    await loadModels(true).catch(() => {});
    const need = ["whisper"].concat(d.diarize ? ["diarization"] : [], ttsNeed(d.tts, d.lang), effVc(d) !== "none" ? ["engine", "chatterbox-vc"] : []);
    const miss = missing(need);
    if (miss.length) return handleStartError("MODEL_MISSING:" + miss[0]);
    startBtn.disabled = true; startBtn.textContent = t("starting");
    try {
      const p = await invoke("create_project", { name: d.name, sourceKind: d.kind, source: d.kind === "file" ? d.file : d.url,
        targetLang: d.lang, keepBackground: d.keepBg, tts: d.tts, vc: effVc(d), diarize: d.diarize, speakersN: d.speakersN,
        uploadSplit: d.tts === "upload" && d.upMode === "split" });
      try { await invoke("start_project", { id: p.id }); }
      catch (x) { handleStartError(x); go("project", p.id); return; }
      S.draft = { ...d, file: null, url: "", name: "" };
      S.live[p.id] = { status: "running", progress: 0, stage: "transcribe" };
      go("project", p.id);
    } catch (x) { toast(errText(x), true); }
    finally { startBtn.disabled = false; startBtn.textContent = t("start"); }
  }

  wrap.append(...[
    h("div", { class: "card" }, h("div", { class: "row" }, h("h3", { class: "grow" }, t("mode_simple")), h("span", { class: "free-tag" }, "v" + (S.info.version || ""))),
      h("p", { class: "desc", style: "margin:6px 0 0" }, t("mode_simple_d"))),
    h("div", { class: "card" }, h("h3", { style: "margin-bottom:14px" }, t("source")), seg, srcBody,
      h("div", { class: "field", style: "margin:18px 0 0" }, h("label", {}, t("name")), nameInp)),
    h("div", { class: "card" }, h("h3", {}, t("dub_lang")), h("p", { class: "desc" }, t("dub_lang_hint")), langSel),
    h("div", { class: "card" }, h("h3", { style: "margin-bottom:14px" }, t("dub_settings")), opts),
    h("div", { class: "card" }, h("div", { class: "row" },
      h("div", { class: "grow" }, h("h3", {}, t("keep_bg_q")), h("p", { class: "desc", style: "margin:0" }, t("keep_bg_why"))), bgSeg)),
    h("div", { class: "sticky-foot" }, estBox, startBtn)].filter(Boolean));
  return wrap;
}

async function copyText(text) {
  try { await navigator.clipboard.writeText(text); }
  catch {
    const ta = h("textarea", { style: "position:fixed;opacity:0" }); ta.value = text; document.body.append(ta); ta.select();
    document.execCommand("copy"); ta.remove();
  }
  toast(t("copied"));
}
function copyBlock(text, rows) {
  const ta = h("textarea", { class: "input mono", readonly: true, rows: rows || 8 }); ta.value = text;
  return h("div", { class: "copy-block" },
    h("div", { class: "row", style: "justify-content:flex-end;margin-bottom:8px" }, h("button", { class: "btn primary sm", onclick: () => copyText(text) }, "📋 " + t("copy"))), ta);
}
const linkBtns = (links) => h("div", { class: "row wrap", style: "margin-top:10px" },
  h("span", { class: "muted small" }, t("open_in")), links.map(([name, url]) => h("button", { class: "btn sm", onclick: () => openUrl(url) }, svg(I.link, 13), name)));

/** Foydalanuvchidan kutilayotgan amal kartasi (Pro: ovozlar; Qo'lda: tarjima / audio). */
function waitingCard(p, redraw) {
  const w = p.waiting || {};
  const resume = async () => {
    try { await invoke("start_project", { id: p.id }); S.live[p.id] = { status: "running", progress: p.progress, stage: p.stage }; redraw(); }
    catch (x) { handleStartError(x); }
  };
  const box = h("div", { class: "card wait-card" });
  if (w.kind === "voices") {
    const chosen = { ...(p.voices || {}) };
    const eng = p.tts, key = eng + ":" + p.target_lang;
    const list = h("div", { class: "speakers" });
    const single = !p.diarize;
    const drawList = () => {
      const vs = S.voices[key] || {};
      if (vs.err) { list.replaceChildren(h("div", { class: "err" }, errText(vs.err)), h("button", { class: "btn sm", onclick: () => { delete S.voices[key]; loadVoices(eng, p.target_lang).then(drawList); drawList(); } }, t("retry"))); return; }
      if (!vs.list) { list.replaceChildren(h("div", { class: "row muted" }, h("div", { class: "spin" }), "…")); return; }
      if (!vs.list.length) { list.replaceChildren(h("div", { class: "err" }, t("E_LANG_NOT_SUPPORTED"))); return; }
      list.replaceChildren(...p.speakers.map((sp, i) => {
        if (eng === "chatterbox" && !chosen[sp.id]) chosen[sp.id] = "clone";
        const sel = h("select", { class: "input", onchange: (e) => { chosen[sp.id] = e.target.value; stopAudio(); } },
          eng !== "chatterbox" && h("option", { value: "" }, "— " + t("choose_voice") + " —"),
          vs.list.map((v) => h("option", { value: v.id, selected: chosen[sp.id] === v.id }, voiceLabel(eng, v))));
        return h("div", { class: "speaker" },
          h("div", { class: "av" }, single ? "🎙" : i + 1),
          h("div", { class: "grow" }, h("div", { class: "nm" }, single ? t("voice") : `${t("speaker")} ${i + 1}`),
            h("div", { class: "muted small" }, `${sp.lines} ${t("lines_n")} · ${Math.round(sp.seconds)}s`)),
          sp.sample && h("div", { class: "row small muted" }, t("original_voice"), playButton("sample:" + sp.id, async () => sp.sample)),
          h("div", { class: "row", style: "min-width:280px" }, sel,
            playButton("pv:" + sp.id, async () => { if (!chosen[sp.id]) throw t("choose_voice"); return invoke("preview_voice", { engine: eng, voice: chosen[sp.id], lang: p.target_lang }); })));
      }));
    };
    loadVoices(eng, p.target_lang).then(drawList);
    drawList();
    box.append(h("h3", {}, single ? t("w_voice1_t") : t("w_voices_t")), h("p", { class: "desc" }, single ? t("w_voice1_d") : t("w_voices_d")), list,
      p.vc !== "none" && h("p", { class: "hint", style: "margin:10px 0 0" }, t("vc_hint")),
      h("div", { class: "row", style: "justify-content:flex-end;margin-top:14px" }, h("button", { class: "btn primary", onclick: async () => {
        if (p.speakers.some((sp) => !chosen[sp.id])) return toast(t("E_NO_VOICE"), true);
        try { await invoke("submit_voices", { id: p.id, voices: chosen }); await resume(); } catch (x) { toast(errText(x), true); }
      } }, t("continue"))));
    return box;
  }
  if (w.kind === "translation" || w.kind === "audio") {
    const partN = (w.part || 0) + 1;
    const total = (p.parts || []).length;
    const manualMode = p.tts === "upload";
    box.append(h("div", { class: "row" }, h("span", { class: "badge running" }, `${t("part")} ${partN} / ${total}`),
      manualMode ? h("div", { class: "steps-mini grow" }, h("span", { class: w.kind === "translation" ? "on" : "done" }, "1. " + t("w_tr_short")), h("span", { class: w.kind === "audio" ? "on" : "" }, "2. " + t("w_audio_short")))
        : h("div", { class: "grow muted small" }, t("w_tr_auto_note"))));
    const body = h("div", {}, h("div", { class: "row muted" }, h("div", { class: "spin" }), "…"));
    box.append(body);
    invoke("manual_info", { id: p.id }).then((info) => {
      if (!info) return;
      if (info.kind === "translation") {
        const paste = h("textarea", { class: "input mono", rows: 8, placeholder: t("paste_ph") });
        const err = h("div", { class: "err" });
        body.replaceChildren(
          h("h3", { style: "margin-top:14px" }, manualMode ? t("w_tr_t") : t("w_tr_short")), h("p", { class: "desc" }, t("w_tr_d").replace("{n}", info.count)),
          copyBlock(info.prompt, 9),
          linkBtns([["ChatGPT", "https://chatgpt.com/"], ["Gemini", "https://gemini.google.com/app"], ["DeepSeek", "https://chat.deepseek.com/"], ["Claude", "https://claude.ai/new"]]),
          h("h3", { style: "margin-top:20px" }, t("w_tr_paste")), paste, err,
          h("div", { class: "row", style: "justify-content:flex-end;margin-top:12px" }, h("button", { class: "btn primary", onclick: async () => {
            err.textContent = "";
            try { await invoke("submit_translation", { id: p.id, part: info.part, text: paste.value }); if (manualMode) redraw(); else await resume(); }
            catch (x) { err.textContent = errText(x); }
          } }, t("check_continue"))));
      } else if (info.by_speaker && info.by_speaker.length) {
        // har bir gapiruvchiga alohida audio: o'z matni, asl ovozidan namuna, o'z fayli
        S.onDropAudio = null;
        const spName = (sp) => { const i = (p.speakers || []).findIndex((x) => x.id === sp); return `${t("speaker")} ${i >= 0 ? i + 1 : sp}`; };
        const upload = async (sp, path) => {
          try {
            const ready = await invoke("submit_audio", { id: p.id, part: info.part, path, speaker: sp });
            if (ready) await resume(); else redraw();
          } catch (x) { toast(errText(x), true); }
        };
        const done = info.by_speaker.filter((b) => b.uploaded).length;
        body.replaceChildren(
          h("h3", { style: "margin-top:14px" }, t("w_audio_split_t")),
          h("p", { class: "desc" }, t("w_audio_split_d").replace("{n}", info.by_speaker.length)),
          linkBtns([["Google AI Studio (Gemini 3.8 Flash TTS)", "https://aistudio.google.com/generate-speech"], ["ElevenLabs v4", "https://elevenlabs.io/app/speech-synthesis/text-to-speech"]]),
          h("p", { class: "hint", style: "margin:10px 0 14px" }, t("audio_hint")),
          ...info.by_speaker.map((b) => h("div", { class: "card", style: "margin-bottom:12px" },
            h("div", { class: "row", style: "margin-bottom:8px" },
              h("b", { class: "grow" }, `${spName(b.speaker)} · ${b.lines} ${t("lines_n")}`),
              b.sample && h("span", { class: "row small muted" }, t("original_voice_hint"), playButton("sample:" + b.speaker, async () => b.sample)),
              h("span", { class: "badge " + (b.uploaded ? "done" : "") }, b.uploaded ? "✓ " + t("uploaded") : t("not_uploaded"))),
            copyBlock(b.text, 5),
            h("div", { class: "row", style: "justify-content:flex-end;margin-top:10px" },
              h("button", { class: "btn " + (b.uploaded ? "" : "primary"), onclick: async () => {
                try { const f = await invoke("pick_file", { kind: "audio" }); if (f) upload(b.speaker, f); } catch (x) { toast(errText(x), true); }
              } }, svg(I.upload, 16), " ", b.uploaded ? t("replace_audio") : t("pick_audio"))))),
          h("div", { class: "muted small" }, t("uploaded_count").replace("{a}", done).replace("{n}", info.by_speaker.length)));
      } else {
        const submitAudio = async (path) => {
          try { await invoke("submit_audio", { id: p.id, part: info.part, path, speaker: null }); S.onDropAudio = null; await resume(); }
          catch (x) { toast(errText(x), true); }
        };
        S.onDropAudio = submitAudio;
        body.replaceChildren(
          h("h3", { style: "margin-top:14px" }, t("w_audio_t")), h("p", { class: "desc" }, t("w_audio_d")),
          info.sample ? h("div", { class: "row small muted", style: "margin-bottom:10px" }, t("original_voice_hint"), playButton("sample:manual", async () => info.sample)) : "",
          copyBlock(info.tts_text || "", 8),
          linkBtns([["Google AI Studio (Gemini 3.8 Flash TTS)", "https://aistudio.google.com/generate-speech"], ["ElevenLabs v4", "https://elevenlabs.io/app/speech-synthesis/text-to-speech"]]),
          h("p", { class: "hint", style: "margin:10px 0 0" }, t("audio_hint")),
          h("div", { class: "drop", id: "drop", style: "margin-top:16px", onclick: async () => { try { const f = await invoke("pick_file", { kind: "audio" }); if (f) submitAudio(f); } catch (x) { toast(errText(x), true); } } },
            h("div", { class: "ic" }, svg(I.upload, 22)), h("b", {}, t("drop_audio")), h("span", { class: "hint" }, "MP3, WAV, M4A, OGG…")));
      }
    }).catch((x) => body.replaceChildren(h("div", { class: "err" }, errText(x))));
    return box;
  }
  return null;
}

// ---------- loyiha sahifasi
const STAGES_ALL = ["transcribe", "separate", "translate", "tts", "sync", "render"];
function projectPage() {
  const wrap = h("div", { class: "page" });
  const draw = async () => {
    let p;
    try { p = await invoke("get_project", { id: S.projectId }); } catch { return go("projects"); }
    const live = S.live[p.id] || {};
    const status = live.status || p.status;
    const progress = status === "done" ? 1 : (live.progress != null ? live.progress : p.progress);
    const stage = live.stage || p.stage;
    const parts = live.parts || p.parts;
    const running = status === "running";
    const waiting = status === "waiting";

    const actions = h("div", { class: "row" });
    if (running) actions.append(h("button", { class: "btn", onclick: () => invoke("cancel_project", { id: p.id }) }, t("cancel")));
    else if (status !== "done" && !waiting) actions.append(h("button", { class: "btn primary", onclick: async () => {
      try { await invoke("start_project", { id: p.id }); S.live[p.id] = { status: "running", progress: p.progress, stage: p.stage }; draw(); }
      catch (x) { handleStartError(x); } } }, p.parts.length ? t("resume") : t("start")));
    actions.append(h("button", { class: "btn ghost", title: "log.txt", onclick: () => logModal(p.id) }, "📄 " + t("log")));
    if (!running) actions.append(h("button", { class: "btn ghost danger", onclick: () => modal({ title: t("delete_q"), text: t("delete_q2"),
      actions: [{ label: t("no") }, { label: t("delete"), cls: "primary", fn: async () => { await invoke("delete_project", { id: p.id }); go("projects"); } }] }) }, t("delete")));

    const STAGES = p.keep_background === false ? STAGES_ALL.filter((x) => x !== "separate") : STAGES_ALL;
    const si = STAGES.indexOf(stage === "part_done" ? "render" : stage);
    const modeLabel = t("mode_simple");
    const out = [];
    out.push(h("button", { class: "back", onclick: () => go("projects") }, svg(I.back, 16), t("back")));
    out.push(head(p.name, [modeLabel, langName(p.target_lang), p.keep_background === false ? t("no_bg") : null,
      p.duration_ms ? fmtTime(p.duration_ms) : null].filter(Boolean).join(" · "), actions));

    // umumiy holat
    out.push(h("div", { class: "card" },
      h("div", { class: "row" }, statusBadge(status), h("div", { class: "grow muted small" }, (running || waiting) ? t("st_" + stage) || "" : ""), h("b", {}, Math.round(progress * 100) + "%")),
      h("div", { class: "bar big", style: "margin-top:12px" }, h("i", { style: `width:${progress * 100}%` })),
      running && h("div", { class: "stages" }, STAGES.map((s, i) => h("div", { class: "stage" + (i === si ? " on" : i < si ? " done" : "") }, h("i"), t("st_" + s)))),
      running && h("div", { class: "detail-line" }, live.detail || ""),
      (live.error || p.error) && status === "error" && h("div", { class: "err", style: "margin-top:12px" }, errText(live.error || p.error))));

    if (waiting) out.push(waitingCard(p, draw));

    // natija
    if (status === "done" && p.output) out.push(resultCard(p.output, t("result"), p.id));

    // partlar
    if (parts && parts.length) {
      out.push(h("h3", { style: "margin:26px 0 12px;font-size:15px" }, `${t("parts")} · ${parts.length}`));
      out.push(h("div", { class: "parts" }, parts.map((pt) => {
        const done = pt.status === "done" && pt.output;
        const el = h("div", { class: "part" + (done ? " done" : "") },
          h("div", { class: "part-top" }, h("div", { class: "part-n" }, pt.index + 1),
            h("div", { class: "grow" }, h("div", { style: "font-weight:600" }, `${t("part")} ${pt.index + 1}`), h("div", { class: "muted small" }, `${fmtTime(pt.start_ms)} – ${fmtTime(pt.end_ms)}`)),
            done ? h("div", { class: "row" },
              h("button", { class: "btn sm", onclick: () => toggleVideo(el, pt.output) }, svg(I.play, 12), t("open")),
              h("button", { class: "btn sm ghost", onclick: () => invoke("reveal_path", { path: pt.output }) }, t("reveal")))
              : statusBadge(pt.status)));
        return el;
      })));
    }
    wrap.replaceChildren(...out.filter(Boolean));
  };
  wrap._draw = draw;
  draw();
  return wrap;
}
function toggleVideo(el, path) {
  const v = el.querySelector("video");
  if (v) { v.remove(); return; }
  el.append(h("video", { src: fileSrc(path), controls: true, autoplay: true }));
}
function resultCard(path, title, id) {
  const subBox = h("div", { class: "row wrap", style: "margin-top:12px" });
  if (id) {
    const srtBtn = h("button", { class: "btn sm", id: "srt-btn", onclick: async () => {
      srtBtn.disabled = true; srtBtn.textContent = t("srt_making");
      try { if (await invoke("save_srt", { id })) toast(t("saved")); } catch (x) { toast(errText(x), true); }
      finally { srtBtn.disabled = false; srtBtn.textContent = t("sub_srt"); }
    } }, t("sub_srt"));
    subBox.append(h("span", { class: "muted small" }, t("subtitles") + ":"), srtBtn);
  }
  return h("div", { class: "card result" },
    h("div", { class: "row" }, h("h3", { class: "grow" }, title),
      h("button", { class: "btn sm ghost", onclick: () => invoke("reveal_path", { path }) }, t("reveal")),
      h("button", { class: "btn sm primary", onclick: async () => {
        try { if (await invoke("save_file", { from: path })) toast(t("saved")); } catch (x) { toast(errText(x), true); }
      } }, t("save_as"))),
    h("video", { src: fileSrc(path), controls: true }),
    id && subBox);
}

// ---------- sozlamalar
const STEP = { download: "step_download", extract: "step_extract", python: "step_python", torch: "step_torch", packages: "step_packages", check: "step_check", fetch: "step_fetch" };
/** Modellar bo'limida: o'rnatilgan ovoz modelining ovozlarini eshitib ko'rish (namuna bir marta yaratilib saqlanadi). */
const TRY_ENGINE = { edge: "edge", "chatterbox-multi": "chatterbox", silero: "silero", kokoro: "kokoro" };
function voiceTry(m) {
  const eng = TRY_ENGINE[m.id];
  if (!eng || !m.installed || !S.langs) return null;
  const langs = S.langs.filter((l) => m.id === "edge" ? true : m.id === "chatterbox-multi" ? l.chatterbox : !!l[eng]);
  if (!langs.length) return null;
  const st = (S.tryVoice[m.id] = S.tryVoice[m.id] || { lang: langs.some((l) => l.code === S.lang) ? S.lang : langs[0].code, voice: "" });
  const box = h("div", { class: "row wrap", style: "gap:8px;margin-top:10px" });
  const draw = () => {
    const key = eng + ":" + st.lang;
    const vs = S.voices[key] || {};
    const voices = (vs.list || []).filter((v) => v.id !== "clone");
    if (voices.length && !voices.some((v) => v.id === st.voice)) st.voice = voices[0].id;
    const langSel = h("select", { class: "input", style: "max-width:170px", onchange: (e) => { st.lang = e.target.value; st.voice = ""; loadVoices(eng, st.lang).then(draw); draw(); } },
      langs.map((l) => h("option", { value: l.code, selected: l.code === st.lang }, l.name)));
    const voiceSel = h("select", { class: "input", style: "max-width:240px", disabled: !voices.length, onchange: (e) => { st.voice = e.target.value; stopAudio(); } },
      voices.map((v) => h("option", { value: v.id, selected: v.id === st.voice }, voiceLabel(eng, v))));
    box.replaceChildren(h("span", { class: "muted small" }, t("try_voice")), langSel, vs.list ? voiceSel : h("div", { class: "spin" }),
      voices.length && playButton("try:" + m.id + ":" + st.lang + ":" + st.voice, async () => invoke("preview_voice", { engine: eng, voice: st.voice, lang: st.lang })));
  };
  loadVoices(eng, st.lang).then(draw);
  draw();
  return box;
}

function modelCard(m) {
  const dl = S.dl[m.id];
  const busy = S.models && S.models.busy;
  const gpuName = t("dev_" + ((S.models && S.models.gpu) || "none"));
  const desc = t("mdesc_" + m.id).replace("{dev}", gpuName);
  const r = rtfOf(m.id);
  const speed = m.kind !== "engine" && r.v ? h("span", { class: "muted small" }, `${t("m_speed")}: ${t("m_rtf").replace("{t}", fmtDur(r.v * 60))} · ${r.measured ? t("m_measured") : t("m_guess")}`) : null;
  // CPU va GPU uchun taxminiy tezlik (har doim ko'rinadi — qaysi kompyuterga mosligini tanlash uchun)
  const cg = m.kind !== "engine" && !m.online && m.rtf_cpu ? h("span", { class: "muted small" }, t("m_cpu_gpu").replace("{c}", fmtDur(m.rtf_cpu * 60)).replace("{g}", fmtDur(m.rtf_gpu * 60))) : null;
  const tags = h("div", { class: "row wrap", style: "gap:6px" },
    m.installed ? h("span", { class: "badge done" }, "● " + t("m_installed")) : h("span", { class: "badge" }, t("m_not_installed")),
    m.recommended && h("span", { class: "free-tag" }, t("m_recommended")),
    m.online && h("span", { class: "badge" }, t("m_online")),
    m.needs_engine && h("span", { class: "badge" }, t("m_needs_engine")),
    m.size_mb > 0 && h("span", { class: "muted small" }, m.size_mb >= 1000 ? `~${(m.size_mb / 1024).toFixed(1)} GB` : `~${m.size_mb} MB`),
    m.ram_gb > 0 && h("span", { class: "muted small" }, "· " + t("m_ram").replace("{n}", m.ram_gb)));
  let action;
  if (dl) {
    const pct = dl.total ? dl.done / dl.total : 0;
    action = h("div", { style: "min-width:260px" },
      h("div", { class: "row" }, h("div", { class: "grow small" }, t(STEP[dl.step] || "step_download") +
        (dl.total ? ` · ${Math.round(dl.done / 1048576)} / ${Math.round(dl.total / 1048576)} MB` : " …")),
        h("button", { class: "btn sm ghost", onclick: () => invoke("cancel_install") }, t("cancel"))),
      h("div", { class: "bar", style: "margin-top:8px" }, h("i", { style: `width:${dl.total ? pct * 100 : 15}%` })));
  } else if (m.builtin) {
    action = h("span", { class: "muted small" }, t("m_builtin"));
  } else if (m.installed) {
    action = h("button", { class: "btn sm ghost danger", disabled: !!busy, onclick: () => modal({ title: t("m_remove_q"), text: t("m_remove_d"),
      actions: [{ label: t("no") }, { label: t("m_remove"), cls: "primary", fn: async () => { try { await invoke("remove_model", { id: m.id }); await loadModels(true); render(); } catch (x) { toast(errText(x), true); } } }] }) }, t("m_remove"));
  } else {
    action = h("button", { class: "btn primary sm", disabled: !!busy, onclick: async () => {
      S.dl[m.id] = { step: "download", done: 0, total: 0 }; render();
      try { await invoke("install_model", { id: m.id }); toast("✓ " + t("mname_" + m.id)); }
      catch (x) { if (String(x) !== "CANCELED") toast(errText(x), true); }
      finally { delete S.dl[m.id]; await loadModels(true); render(); }
    } }, t("m_download"));
  }
  return h("div", { class: "card model-card", id: "mc-" + m.id },
    h("div", { class: "row", style: "align-items:flex-start" },
      h("div", { class: "grow" }, h("h3", {}, t("mname_" + m.id)), h("p", { class: "desc", style: "margin:4px 0 8px" }, desc), tags, speed && h("div", { style: "margin-top:6px" }, speed), cg && h("div", { style: "margin-top:2px" }, cg), voiceTry(m)),
      action));
}

function modelsSection() {
  const box = h("div", {}, h("div", { class: "row muted" }, h("div", { class: "spin" }), "…"));
  const draw = () => {
    const ms = (S.models && S.models.models) || [];
    const busy = S.models && S.models.busy;
    const benchBtn = h("button", { class: "btn", disabled: !!busy || S.benching, onclick: async () => {
      S.benching = true; S.bench = {}; render();
      try { S.models = await invoke("bench_models"); } catch (x) { if (String(x) !== "CANCELED") toast(errText(x), true); }
      finally { S.benching = false; await loadModels(true); render(); }
    } }, svg(I.cpu, 15), S.benching ? t("bench_running") : t("bench_btn"));
    box.replaceChildren(
      h("div", { class: "row", style: "margin:4px 0 4px" }, h("h3", { class: "grow", style: "font-size:15px" }, t("models_title")), benchBtn),
      h("p", { class: "desc" }, t("models_desc") + " " + t("bench_d")),
      ...ms.map(modelCard));
  };
  loadModels(true).then(draw).catch((x) => box.replaceChildren(h("div", { class: "err" }, errText(x))));
  if (S.models) draw();
  return box;
}

function settingsPage() {
  const wrap = h("div", { class: "page" }, head(t("settings_title")));
  wrap.append(
    modelsSection(),
    h("div", { class: "card" }, h("h3", { style: "margin-bottom:12px" }, t("ui_lang")), langPills()),
    h("div", { class: "card" }, h("h3", { style: "margin-bottom:12px" }, t("theme")), h("p", { class: "desc" }, " "),
      h("div", { class: "row" }, [["light", "light"], ["dark", "dark"]].map(([k, l]) =>
        h("button", { class: "lang-pill" + (S.theme === k ? " on" : ""), onclick: () => { S.theme = k; localStorage.setItem("theme", k); document.documentElement.dataset.theme = k; render(); } }, t(l))))),
    h("div", { class: "card" }, h("h3", {}, t("account")),
      h("p", { class: "desc" }, `${(S.auth.sub && S.auth.sub.username) || S.auth.username || ""} · ${t("version")} ${S.info.version || ""}`),
      h("div", { class: "row" }, h("button", { class: "btn", onclick: () => openUrl(S.info.bot_url) }, t("open_bot")),
        h("button", { class: "btn ghost danger", onclick: doLogout }, t("logout")))));
  return wrap;
}

// ---------- yangiliklar
const seenNews = () => Number(localStorage.getItem("newsSeen") || 0);
const unreadNews = () => S.news.filter((n) => n.id > seenNews()).length;
async function loadNews() {
  try { const r = await invoke("list_news"); S.news = (r && r.news) || []; } catch { /* internet yo'q */ }
}
function newsPage() {
  const wrap = h("div", { class: "page" }, head(t("news_title"), t("news_sub")));
  const body = h("div", {}, h("div", { class: "row muted" }, h("div", { class: "spin" }), "…"));
  wrap.append(body);
  loadNews().then(() => {
    const top = S.news.length ? S.news[0].id : 0;
    if (top > seenNews()) { localStorage.setItem("newsSeen", String(top)); setTimeout(render, 0); }
    if (!S.news.length) { body.replaceChildren(h("div", { class: "empty" }, h("div", { class: "big" }, svg(I.news, 24)), h("h3", {}, t("news_empty")))); return; }
    body.replaceChildren(...S.news.map((n) => h("div", { class: "card news-item" },
      h("div", { class: "muted small", style: "margin-bottom:8px" }, fmtDate(n.created_at)),
      h("div", { class: "news-text" }, n.text))));
  });
  return wrap;
}

// ---------- tariflar
function plansPage() {
  const wrap = h("div", { class: "page" }, head(t("plans_title"), t("plans_sub")));
  const body = h("div", { class: "plans" }, h("div", { class: "row muted" }, h("div", { class: "spin" }), "…"));
  wrap.append(body);
  invoke("list_plans").then((r) => {
    S.plans = r;
    const money = (n) => n.toLocaleString("ru-RU").replace(/,/g, " ") + (S.lang === "ru" ? " сум" : S.lang === "en" ? " UZS" : " so‘m");
    body.replaceChildren(...(r.plans || []).map((p) => h("button", { class: "card plan", onclick: () => openUrl(r.bot_url || S.info.bot_url) },
      h("div", { class: "muted small" }, `${p.days} ${t("days")}`),
      h("h3", {}, p.title[S.lang] || p.title.uz),
      h("div", { class: "price" }, money(p.price)),
      h("span", { class: "btn primary sm", style: "margin-top:12px" }, t("plan_buy")))));
  }).catch((x) => body.replaceChildren(h("div", { class: "err" }, errText(x)),
    h("button", { class: "btn primary", style: "margin-top:12px", onclick: () => openUrl(S.info.bot_url) }, t("open_bot"))));
  return wrap;
}

// ---------- yordam (support)
function supportPage() {
  const wrap = h("div", { class: "page" }, head(t("support_title"), t("support_sub")));
  const thread = h("div", { class: "chat" }, h("div", { class: "row muted" }, h("div", { class: "spin" }), "…"));
  const ta = h("textarea", { class: "input", rows: 3, placeholder: t("support_ph"), maxlength: 2000 });
  const send = h("button", { class: "btn primary", onclick: async () => {
    const text = ta.value.trim();
    if (!text) return;
    send.disabled = true;
    try { await invoke("support_send", { text }); ta.value = ""; toast(t("support_sent")); await load(); }
    catch (x) { toast(errText(x), true); }
    finally { send.disabled = false; }
  } }, t("support_send"));
  const fmt = (ts) => { const d = new Date(ts * 1000); return `${fmtDate(ts)} ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`; };
  async function load() {
    try {
      const r = await invoke("support_thread");
      const ms = (r && r.messages) || [];
      if (!ms.length) { thread.replaceChildren(h("div", { class: "muted", style: "padding:18px;text-align:center" }, t("support_empty"))); return; }
      thread.replaceChildren(...ms.map((m) => h("div", { class: "msg " + (m.sender === "admin" ? "them" : "me") },
        h("div", { class: "who" }, (m.sender === "admin" ? t("support_admin") : t("support_you")) + " · " + fmt(m.created_at)),
        h("div", { class: "txt" }, m.text))));
      thread.scrollTop = thread.scrollHeight;
    } catch (x) { thread.replaceChildren(h("div", { class: "err" }, errText(x))); }
  }
  load();
  // ochiq turganida javoblarni tekshirib turamiz
  const timer = setInterval(() => { if (S.route !== "support" || !document.body.contains(thread)) { clearInterval(timer); return; } load(); }, 30000);
  wrap.append(h("div", { class: "card" }, thread, h("div", { style: "margin-top:12px" }, ta),
    h("div", { class: "row", style: "justify-content:flex-end;margin-top:10px" }, send)));
  return wrap;
}

// ------------------------------------------------------------------ hodisalar
T.event.listen("model", (e) => {
  const v = e.payload || {};
  if (v.ready || v.error) { delete S.dl[v.id]; return; }
  S.dl[v.id] = { step: v.step, done: v.done, total: v.total };
  if (S.route !== "settings") return;
  const old = document.getElementById("mc-" + v.id);
  const m = mInfo(v.id);
  if (old && m.id) old.replaceWith(modelCard(m));
});
T.event.listen("bench", (e) => {
  const v = e.payload || {};
  if (!S.models || !v.data || v.data.running) return;
  const m = (S.models.models || []).find((x) => x.id === v.id);
  if (m && v.data.rtf) m.bench = { rtf: v.data.rtf, device: v.data.device };
  if (v.data.error) toast(`${t("mname_" + v.id) || v.id}: ${errText(v.data.error)}`, true);
  const old = document.getElementById("mc-" + v.id);
  if (old && m) old.replaceWith(modelCard(m));
});

T.event.listen("progress", (e) => {
  const v = e.payload;
  if (v.detail) {  // Replicate holati / log qatori — sahifani qayta chizmasdan
    const cur = S.live[v.id] || {};
    S.live[v.id] = { ...cur, detail: v.detail };
    const el = document.querySelector(".detail-line");
    if (el && S.route === "project" && S.projectId === v.id) el.textContent = v.detail;
    return;
  }
  const cur = S.live[v.id] || {};
  S.live[v.id] = { ...cur, ...v, status: v.status || cur.status || "running" };
  if (v.final) delete S.live[v.id].final;
  const main = document.getElementById("main");
  const pg = main && main.firstChild;
  if (S.route === "project" && S.projectId === v.id && pg && pg._draw) {
    if (v.parts || v.final || v.stage !== cur.stage) pg._draw();
    else {
      const bar = pg.querySelector(".bar.big > i"); const pct = pg.querySelector(".card .row b");
      if (bar) bar.style.width = v.progress * 100 + "%";
      if (pct) pct.textContent = Math.round(v.progress * 100) + "%";
    }
  } else if (S.route === "projects" && (v.final || v.parts)) render();
  if (v.final) {
    if (v.status === "done") toast("✓ " + t("result"));
    else if (v.status === "error") toast(errText(v.error), true);
  }
});

T.event.listen("tauri://drag-drop", (e) => {
  const paths = e.payload && e.payload.paths;
  if (S.route === "project" && S.onDropAudio && paths && paths.length) { S.onDropAudio(paths[0]); return; }
  if (S.route === "new" && paths && paths.length) {
    S.draft.kind = "file"; S.draft.file = paths[0];
    if (!S.draft.name) S.draft.name = paths[0].split(/[\\/]/).pop().replace(/\.[^.]+$/, "");
    render();
  }
});
T.event.listen("tauri://drag-enter", () => { const d = document.getElementById("drop"); if (d) d.classList.add("over"); });
T.event.listen("tauri://drag-leave", () => { const d = document.getElementById("drop"); if (d) d.classList.remove("over"); });
document.addEventListener("contextmenu", (e) => { if (!["INPUT", "TEXTAREA"].includes(e.target.tagName)) e.preventDefault(); });

// ------------------------------------------------------------------ ishga tushish
(async () => {
  S.info = await invoke("app_info");
  S.langs = await invoke("list_langs");
  const running = await invoke("running_project");
  if (running) S.live[running] = { status: "running" };
  root.replaceChildren(h("div", { style: "height:100%;display:grid;place-items:center" }, h("div", { class: "spin" })));
  try { S.auth = await invoke("auth_status"); } catch { S.auth = { logged_in: false }; }
  render();
  if (S.auth.logged_in) { loadModels().catch(() => {}); loadNews().then(() => { if (unreadNews() && S.route !== "news") render(); }); }
  // yangiliklarni vaqti-vaqti bilan tekshirish
  setInterval(async () => { if (S.auth && S.auth.logged_in) { const before = unreadNews(); await loadNews(); if (unreadNews() !== before && S.route !== "new") render(); } }, 15 * 60 * 1000);
  // obuna holatini vaqti-vaqti bilan yangilash
  setInterval(async () => { if (S.auth && S.auth.logged_in) { try { const a = await invoke("auth_status"); const changed = JSON.stringify(a) !== JSON.stringify(S.auth); S.auth = a; if (changed && S.route !== "new") render(); } catch {} } }, 5 * 60 * 1000);
})();

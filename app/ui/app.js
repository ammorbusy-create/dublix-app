import { DICT } from "./i18n.js";

const T = window.__TAURI__;
const invoke = (cmd, args) => T.core.invoke(cmd, args);
const fileSrc = (p) => T.core.convertFileSrc(p);

// ------------------------------------------------------------------ holat
const S = {
  lang: localStorage.getItem("lang") || "uz",
  theme: localStorage.getItem("theme") || "light",
  auth: null, info: { bot_url: "#" }, keys: {},
  route: "projects", projectId: null,
  langs: [], voices: {}, catalog: null, whisper: { ready: false, dl: null },
  draft: { kind: "file", file: null, url: "", name: "", lang: localStorage.getItem("dubLang") || "uz",
    keepBg: localStorage.getItem("keepBg") !== "0", mode: localStorage.getItem("mode") || "auto",
    stt: localStorage.getItem("stt") || "local", translator: localStorage.getItem("translator") || "manual", tts: localStorage.getItem("tts") || "google:gemini" },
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
  const m = /^(KEY_INVALID|NO_CREDIT|NO_KEY|MODEL_NOT_FOUND):([a-z]+)/.exec(s);
  if (m) return (DICT[S.lang]["E_" + m[1]] || DICT.en["E_" + m[1]] || s).replace("{p}", provName(m[2]));
  if (s.startsWith("RATE_LIMIT")) return t("E_RATE_LIMIT");
  return DICT[S.lang]["E_" + s] || s;
};
document.documentElement.dataset.theme = S.theme;
const PROVIDERS = {
  google: { name: "Google AI Studio", url: "https://aistudio.google.com/apikey", ph: "AIza…" },
  elevenlabs: { name: "ElevenLabs", url: "https://elevenlabs.io/app/settings/api-keys", ph: "sk_…" },
  fal: { name: "fal.ai", url: "https://fal.ai/dashboard/keys", ph: "xxxxxxxx-…:…" },
  deepseek: { name: "DeepSeek", url: "https://platform.deepseek.com/api_keys", ph: "sk-…" },
  replicate: { name: "Replicate", url: "https://replicate.com/account/api-tokens", ph: "r8_…" },
};
const provName = (p) => (PROVIDERS[p] && PROVIDERS[p].name) || p;
const hasKey = (p) => !p || !!S.keys[p];
const engProv = (id) => (id && id.includes(":") ? id.split(":")[0] : id === "local" || id === "manual" ? null : id);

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
    try { S.auth = await invoke("login", { username: u.value, password: p.value }); S.route = "projects"; await refreshKeys(); render(); }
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
    h("button", { class: "btn sm block", style: "margin-top:10px", onclick: () => openUrl(S.info.bot_url) }, t("sub_extend")));
  else subCard = h("div", { class: "sub-card" }, h("div", { class: "t" }, t("sub")), h("div", { class: "v" }, h("span", { class: "dot bad" }), t("sub_none")),
    h("button", { class: "btn primary sm block", style: "margin-top:10px", onclick: () => openUrl(S.info.bot_url) }, t("sub_buy")));
  const name = (sub && sub.username) || S.auth.username || "";
  return h("div", { class: "shell" },
    h("aside", { class: "side" }, logo(),
      nav("new", "plus", t("nav_new")), nav("projects", "folder", t("nav_projects")), nav("settings", "gear", t("nav_settings")),
      h("div", { class: "side-bottom" }, subCard,
        h("div", { class: "user-row" }, h("div", { class: "avatar" }, name.slice(0, 1)), h("div", { class: "n" }, name),
          h("button", { class: "btn ghost icon-btn", title: t("logout"), onclick: doLogout }, svg(I.logout, 16))))),
    h("main", { class: "main", id: "main" }, page()));
}
function go(route, id) { S.route = route; S.projectId = id || null; S.onDropAudio = null; stopAudio(); render(); }
async function doLogout() {
  await invoke("logout");
  S.auth = { logged_in: false }; S.live = {}; S.keys = {}; S.voices = {}; S.catalog = null; S.route = "projects";
  render();
}

function page() {
  if (S.route === "new") return newPage();
  if (S.route === "settings") return settingsPage();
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

/** Tanlangan TTS modelining ovozlari (keshlanadi). */
function loadVoices(engine) {
  const c = S.voices[engine];
  if (c && (c.list || c.loading)) return c.loading || Promise.resolve();
  const e = (S.voices[engine] = { loading: null, list: null, err: null });
  e.loading = invoke("list_voices", { engine }).then((v) => { e.list = v; }).catch((x) => { e.err = x; }).finally(() => { e.loading = null; });
  return e.loading;
}
const voiceName = (engine, id) => { const l = (S.voices[engine] || {}).list || []; const v = l.find((x) => x.id === id); return v ? v.name : id; };

function handleStartError(x) {
  const s = String(x);
  if (s.startsWith("SUB_")) subExpiredModal();
  else if (s === "SESSION_EXPIRED") { S.auth = { logged_in: false }; render(); toast(t("E_SESSION_EXPIRED"), true); }
  else if (s.startsWith("NO_KEY:")) modal({ title: t("need_key_t"), text: errText(s), actions: [{ label: t("close") }, { label: t("open_settings"), cls: "primary", fn: () => go("settings") }] });
  else toast(errText(x), true);
}

async function loadCatalog(force) {
  if (S.catalog && !force) return S.catalog;
  if (!S._catLoading) S._catLoading = invoke("catalog").then((c) => { S.catalog = c; S.whisper.ready = c.whisper && c.whisper.ready; return c; }).finally(() => { S._catLoading = null; });
  return S._catLoading;
}
const usd = (x) => (x < 0.1 ? "<$0.10" : "$" + x.toFixed(2));

/** Bosqich uchun tanlov (SRT / tarjima / TTS). Kaliti yo'q variantlar o'chiq. */
function engineSelect(items, value, onChange) {
  const sel = h("select", { class: "input", onchange: (e) => onChange(e.target.value) },
    items.map((it) => h("option", { value: it.id, selected: it.id === value, disabled: it.disabled }, it.text)));
  return sel;
}

function newPage() {
  const d = S.draft;
  const wrap = h("div", { class: "page" }, head(t("new_title"), t("new_sub")));

  // rejim
  const MODES = [["auto", "mode_auto", "mode_auto_d"], ["manual", "mode_manual", "mode_manual_d"], ["pro", "mode_pro", "mode_pro_d"]];
  const modeBox = h("div", { class: "modes" }, MODES.map(([k, title, desc]) =>
    h("button", { class: "mode" + (d.mode === k ? " on" : ""), onclick: () => { d.mode = k; localStorage.setItem("mode", k); render(); } },
      h("div", { class: "row" }, h("b", { class: "grow" }, t(title)), k === "manual" && h("span", { class: "free-tag" }, t("free"))),
      h("span", { class: "muted small" }, t(desc)))));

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
  const langSel = h("select", { class: "input", onchange: (e) => { d.lang = e.target.value; localStorage.setItem("dubLang", d.lang); stopAudio(); } },
    S.langs.map((l) => h("option", { value: l.code, selected: l.code === d.lang }, `${l.name} — ${l.english}`)));

  // modellar (SRT / tarjima / TTS)
  const models = h("div", {}, h("div", { class: "row muted" }, h("div", { class: "spin" }), "…"));
  const keyNote = (p) => (hasKey(p) ? "" : `  (${t("no_key_short")})`);
  const drawModels = (c) => {
    const pro = d.mode === "pro", manual = d.mode === "manual";
    const stt = c.stt.map((e) => ({ id: e.id, disabled: !e.available || (pro && !e.diarize),
      text: (e.id === "local" ? t("stt_local") : `${e.label} · ${provName(e.provider)}`) + (e.id === "local" ? "" : keyNote(e.provider)) + (pro && !e.diarize ? `  (${t("no_diarize")})` : "") }));
    if (stt.find((x) => x.id === d.stt && x.disabled) || !stt.find((x) => x.id === d.stt)) { const ok = stt.find((x) => !x.disabled); d.stt = ok ? ok.id : d.stt; }
    const trs = [{ id: "manual", text: t("tr_manual") }].concat([...c.translators].sort((a, b) => (b.available - a.available))
      .map((e) => ({ id: e.id, disabled: !e.available, text: `${e.label} · ${provName(e.provider)} — ≈ ${usd(e.usd_per_hour)} / ${t("per_hour")}${keyNote(e.provider)}` })));
    if (!trs.find((x) => x.id === d.translator && !x.disabled)) d.translator = "manual";
    const tts = c.tts.map((e) => ({ id: e.id, disabled: !e.available, text: `${e.label} · ${provName(e.provider)}${keyNote(e.provider)}` }));
    if (!tts.find((x) => x.id === d.tts && !x.disabled)) { const ok = tts.find((x) => !x.disabled); if (ok) d.tts = ok.id; }
    const save = (k) => (v) => { d[k] = v; localStorage.setItem(k, v); drawModels(c); };
    const row = (label, hint, sel) => h("div", { class: "field" }, h("label", {}, label), sel, hint && h("div", { class: "hint", style: "margin-top:6px" }, hint));
    const anyKey = Object.values(S.keys).some(Boolean);
    models.replaceChildren(...[
      row(t("stage_stt"), d.stt === "local" ? (S.whisper.ready ? t("stt_local_ready") : t("stt_local_dl")) : pro ? t("stt_pro_hint") : null, engineSelect(stt, d.stt, save("stt"))),
      !manual && row(t("stage_tr"), d.translator === "manual" ? t("tr_manual_hint") : t("tr_price_hint"), engineSelect(trs, d.translator, save("translator"))),
      !manual && row(t("stage_tts"), null, engineSelect(tts, d.tts, save("tts"))),
      manual && h("p", { class: "desc", style: "margin:0" }, t("how_manual_d")),
      !manual && !anyKey && h("div", { class: "notice", style: "margin-top:10px" }, h("div", { class: "grow" }, h("b", {}, t("need_key_t")), h("span", { class: "muted small" }, t("need_key_sub"))),
        h("button", { class: "btn primary sm", onclick: () => go("settings") }, t("open_settings")))].filter(Boolean));
  };
  loadCatalog().then(drawModels).catch((x) => models.replaceChildren(h("div", { class: "err" }, errText(x))));

  // fon ovozi: savol + sababi
  const bgSeg = h("div", { class: "seg", style: "margin:0" }, [[true, "keep_bg_yes"], [false, "keep_bg_no"]].map(([v, l]) =>
    h("button", { class: d.keepBg === v ? "on" : "", onclick: (e) => { d.keepBg = v; localStorage.setItem("keepBg", v ? "1" : "0"); [...bgSeg.children].forEach((b) => b.classList.remove("on")); e.target.classList.add("on"); } }, t(l))));

  const startBtn = h("button", { class: "btn primary lg", onclick: start }, t("start"));
  async function start() {
    if (d.kind === "file" ? !d.file : !d.url) return toast(t("select_source"), true);
    const need = [d.stt].concat(d.mode === "manual" ? [] : [d.translator, d.tts]).map(engProv).filter(Boolean);
    const miss = need.find((p) => !hasKey(p));
    if (miss) return handleStartError("NO_KEY:" + miss);
    if (d.mode === "pro" && d.stt === "local") return toast(t("E_PRO_NEEDS_CLOUD_STT"), true);
    startBtn.disabled = true; startBtn.textContent = t("starting");
    try {
      const p = await invoke("create_project", { name: d.name, sourceKind: d.kind, source: d.kind === "file" ? d.file : d.url,
        targetLang: d.lang, voice: null, keepBackground: d.keepBg, mode: d.mode, stt: d.stt, translator: d.translator, tts: d.tts });
      try { await invoke("start_project", { id: p.id }); }
      catch (x) { handleStartError(x); go("project", p.id); return; }
      S.draft = { ...d, file: null, url: "", name: "" };
      S.live[p.id] = { status: "running", progress: 0, stage: "transcribe" };
      go("project", p.id);
    } catch (x) { toast(errText(x), true); }
    finally { startBtn.disabled = false; startBtn.textContent = t("start"); }
  }

  wrap.append(...[
    h("div", { class: "card" }, h("h3", { style: "margin-bottom:12px" }, t("mode")), modeBox),
    h("div", { class: "card" }, h("h3", { style: "margin-bottom:14px" }, t("source")), seg, srcBody,
      h("div", { class: "field", style: "margin:18px 0 0" }, h("label", {}, t("name")), nameInp)),
    h("div", { class: "card" }, h("h3", {}, t("dub_lang")), h("p", { class: "desc" }, t("dub_lang_hint")), langSel),
    h("div", { class: "card" }, h("h3", {}, t("models")), h("p", { class: "desc" }, t("models_hint")), models),
    h("div", { class: "card" }, h("h3", {}, t("voice")), h("p", { class: "desc", style: "margin:0" }, d.mode === "manual" ? t("voice_manual") : t("voice_later"))),
    h("div", { class: "card" }, h("div", { class: "row" },
      h("div", { class: "grow" }, h("h3", {}, t("keep_bg_q")), h("p", { class: "desc", style: "margin:0" }, t("keep_bg_why"))), bgSeg)),
    h("div", { class: "sticky-foot" }, startBtn)].filter(Boolean));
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
    const eng = p.tts;
    const list = h("div", { class: "speakers" });
    const single = p.mode !== "pro";
    const drawList = () => {
      const vs = S.voices[eng] || {};
      if (vs.err) { list.replaceChildren(h("div", { class: "err" }, errText(vs.err)), h("button", { class: "btn sm", onclick: () => { delete S.voices[eng]; loadVoices(eng).then(drawList); drawList(); } }, t("retry"))); return; }
      if (!vs.list) { list.replaceChildren(h("div", { class: "row muted" }, h("div", { class: "spin" }), "…")); return; }
      list.replaceChildren(...p.speakers.map((sp, i) => {
        const sel = h("select", { class: "input", onchange: (e) => { chosen[sp.id] = e.target.value; stopAudio(); } },
          h("option", { value: "" }, "— " + t("choose_voice") + " —"),
          vs.list.map((v) => h("option", { value: v.id, selected: chosen[sp.id] === v.id }, [v.name, voiceSub(v)].filter(Boolean).join(" · "))));
        return h("div", { class: "speaker" },
          h("div", { class: "av" }, single ? "🎙" : i + 1),
          h("div", { class: "grow" }, h("div", { class: "nm" }, single ? t("voice") : `${t("speaker")} ${i + 1}`),
            h("div", { class: "muted small" }, `${sp.lines} ${t("lines_n")} · ${Math.round(sp.seconds)}s`)),
          sp.sample && h("div", { class: "row small muted" }, t("original_voice"), playButton("sample:" + sp.id, async () => sp.sample)),
          h("div", { class: "row", style: "min-width:280px" }, sel,
            playButton("pv:" + sp.id, async () => { if (!chosen[sp.id]) throw t("choose_voice"); return invoke("preview_voice", { engine: eng, voice: chosen[sp.id], lang: p.target_lang }); })));
      }));
    };
    loadVoices(eng).then(drawList);
    drawList();
    box.append(h("h3", {}, single ? t("w_voice1_t") : t("w_voices_t")), h("p", { class: "desc" }, single ? t("w_voice1_d") : t("w_voices_d")), list,
      h("div", { class: "row", style: "justify-content:flex-end;margin-top:14px" }, h("button", { class: "btn primary", onclick: async () => {
        if (p.speakers.some((sp) => !chosen[sp.id])) return toast(t("E_NO_VOICE"), true);
        try { await invoke("submit_voices", { id: p.id, voices: chosen }); await resume(); } catch (x) { toast(errText(x), true); }
      } }, t("continue"))));
    return box;
  }
  if (w.kind === "translation" || w.kind === "audio") {
    const partN = (w.part || 0) + 1;
    const total = (p.parts || []).length;
    const manualMode = p.mode === "manual";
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
          linkBtns([["Gemini", "https://gemini.google.com/app"], ["ChatGPT", "https://chatgpt.com/"], ["Claude", "https://claude.ai/new"]]),
          h("h3", { style: "margin-top:20px" }, t("w_tr_paste")), paste, err,
          h("div", { class: "row", style: "justify-content:flex-end;margin-top:12px" }, h("button", { class: "btn primary", onclick: async () => {
            err.textContent = "";
            try { await invoke("submit_translation", { id: p.id, part: info.part, text: paste.value }); if (manualMode) redraw(); else await resume(); }
            catch (x) { err.textContent = errText(x); }
          } }, t("check_continue"))));
      } else {
        const submitAudio = async (path) => {
          try { await invoke("submit_audio", { id: p.id, part: info.part, path }); S.onDropAudio = null; await resume(); }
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
    actions.append(h("button", { class: "btn ghost", title: "log.txt", onclick: () => invoke("open_log", { id: p.id }).catch((x) => toast(errText(x), true)) }, "📄 " + t("log")));
    if (!running) actions.append(h("button", { class: "btn ghost danger", onclick: () => modal({ title: t("delete_q"), text: t("delete_q2"),
      actions: [{ label: t("no") }, { label: t("delete"), cls: "primary", fn: async () => { await invoke("delete_project", { id: p.id }); go("projects"); } }] }) }, t("delete")));

    const STAGES = p.keep_background === false ? STAGES_ALL.filter((x) => x !== "separate") : STAGES_ALL;
    const si = STAGES.indexOf(stage === "part_done" ? "render" : stage);
    const modeLabel = t("mode_" + (p.mode || "auto"));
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
    const subBtn = h("button", { class: "btn sm", onclick: async () => {
      subBtn.disabled = true; subBtn.replaceChildren(h("div", { class: "spin" }), t("sub_making"));
      try {
        const r = await invoke("subtitled_video", { id });
        subBtn.replaceChildren(t("sub_video"));
        if (!r.burned) toast(t("sub_soft"));
        modal({ title: t("sub_ready"), text: r.path, actions: [{ label: t("reveal"), fn: () => invoke("reveal_path", { path: r.path }) },
          { label: t("save_as"), cls: "primary", fn: async () => { try { if (await invoke("save_file", { from: r.path })) toast(t("saved")); } catch (x) { toast(errText(x), true); } } }] });
      } catch (x) { subBtn.replaceChildren(t("sub_video")); toast(errText(x), true); }
      finally { subBtn.disabled = false; }
    } }, t("sub_video"));
    subBox.append(h("span", { class: "muted small" }, t("subtitles") + ":"),
      h("button", { class: "btn sm", onclick: async () => { try { if (await invoke("save_srt", { id })) toast(t("saved")); } catch (x) { toast(errText(x), true); } } }, t("sub_srt")),
      subBtn);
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
function keyCard(prov) {
  const info = PROVIDERS[prov];
  const has = !!S.keys[prov];
  const inp = h("input", { class: "input", type: "password", placeholder: has ? "••••••••••••••••" : info.ph, spellcheck: "false", autocomplete: "off" });
  const err = h("div", { class: "err" });
  const saveBtn = h("button", { class: "btn primary", onclick: async () => {
    err.textContent = ""; if (!inp.value.trim()) return;
    saveBtn.disabled = true; saveBtn.textContent = t("starting");
    try { await invoke("set_provider_key", { provider: prov, value: inp.value }); await refreshKeys(); S.catalog = null; S.voices = {}; toast(t("key_saved")); render(); }
    catch (x) { err.textContent = errText(x); }
    finally { saveBtn.disabled = false; saveBtn.textContent = t("key_save"); }
  } }, t("key_save"));
  return h("div", { class: "card" },
    h("div", { class: "row" }, h("h3", { class: "grow" }, info.name), has && h("span", { class: "badge done" }, "● " + t("key_ok"))),
    h("p", { class: "desc" }, t("key_use_" + prov)),
    h("div", { class: "row" }, h("div", { class: "grow" }, inp), saveBtn), err,
    h("div", { class: "row" },
      h("button", { class: "btn sm ghost", onclick: () => openUrl(info.url) }, svg(I.link, 14), t("key_get")),
      has && h("button", { class: "btn sm ghost danger", onclick: async () => { await invoke("remove_provider_key", { provider: prov }); await refreshKeys(); S.catalog = null; S.voices = {}; render(); } }, t("key_remove"))));
}

function whisperCard() {
  const w = S.whisper;
  const body = h("div", {});
  const draw = () => {
    body.replaceChildren();
    if (w.ready) { body.append(h("span", { class: "badge done" }, "● " + t("whisper_ready"))); return; }
    if (w.dl) {
      const pct = w.dl.total ? w.dl.done / w.dl.total : 0;
      body.append(h("div", { class: "row" }, h("div", { class: "grow small" }, `${Math.round(w.dl.done / 1048576)} / ${Math.round((w.dl.total || 0) / 1048576)} MB`),
        h("button", { class: "btn sm ghost", onclick: () => invoke("cancel_whisper") }, t("cancel"))),
      h("div", { class: "bar", style: "margin-top:8px" }, h("i", { style: `width:${pct * 100}%` })));
      return;
    }
    body.append(h("button", { class: "btn primary", onclick: async () => {
      w.dl = { done: 0, total: 0 }; draw();
      try { await invoke("download_whisper"); w.ready = true; toast(t("whisper_ready")); }
      catch (x) { toast(errText(x), true); }
      finally { w.dl = null; S.catalog = null; draw(); }
    } }, t("whisper_dl")));
  };
  draw();
  body._draw = draw;
  return h("div", { class: "card", id: "whisper-card" }, h("h3", {}, t("whisper_t")), h("p", { class: "desc" }, t("whisper_d")), body);
}

function settingsPage() {
  const wrap = h("div", { class: "page" }, head(t("settings_title")));
  invoke("whisper_status").then((s) => { if (s.ready !== S.whisper.ready) { S.whisper.ready = s.ready; const c = document.getElementById("whisper-card"); if (c) c.replaceWith(whisperCard()); } }).catch(() => {});
  wrap.append(
    h("h3", { style: "margin:4px 0 4px;font-size:15px" }, t("keys_title")), h("p", { class: "desc" }, t("keys_desc")),
    ...Object.keys(PROVIDERS).map(keyCard),
    whisperCard(),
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

// ------------------------------------------------------------------ hodisalar
async function refreshKeys() {
  try { const l = await invoke("provider_keys"); S.keys = Object.fromEntries(l.map((x) => [x.id, x.has_key])); } catch { S.keys = {}; }
}

T.event.listen("whisper", (e) => {
  const v = e.payload || {};
  if (v.ready) S.whisper.ready = true; else if (S.whisper.dl) S.whisper.dl = { done: v.done, total: v.total };
  const c = document.getElementById("whisper-card");
  const b = c && c.lastChild;
  if (b && b._draw) b._draw();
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
  if (S.auth.logged_in) await refreshKeys();
  render();
  // obuna holatini vaqti-vaqti bilan yangilash
  setInterval(async () => { if (S.auth && S.auth.logged_in) { try { const a = await invoke("auth_status"); const changed = JSON.stringify(a) !== JSON.stringify(S.auth); S.auth = a; if (changed && S.route !== "new") render(); } catch {} } }, 5 * 60 * 1000);
})();

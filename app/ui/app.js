import { DICT } from "./i18n.js";

const T = window.__TAURI__;
const invoke = (cmd, args) => T.core.invoke(cmd, args);
const fileSrc = (p) => T.core.convertFileSrc(p);

// ------------------------------------------------------------------ holat
const S = {
  lang: localStorage.getItem("lang") || "uz",
  theme: localStorage.getItem("theme") || "light",
  auth: null, info: { bot_url: "#" }, hasKey: false,
  route: "projects", projectId: null,
  langs: [], voices: null, voicesErr: null,
  draft: { kind: "file", file: null, url: "", name: "", lang: localStorage.getItem("dubLang") || "uz", voice: localStorage.getItem("voice") || "", keepBg: localStorage.getItem("keepBg") !== "0" },
  live: {}, running: null,
};
const t = (k) => (DICT[S.lang] && DICT[S.lang][k]) || DICT.en[k] || k;
const errText = (e) => {
  const s = String(e && e.message ? e.message : e);
  if (s.startsWith("SUB_")) return t("sub_expired_t");
  if (s.startsWith("NETWORK")) return t("E_NETWORK");
  return DICT[S.lang]["E_" + s] || s;
};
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
const openUrl = (u) => T.opener.openUrl(u);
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
    try { S.auth = await invoke("login", { username: u.value, password: p.value }); S.route = "projects"; render(); refreshKey(); }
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
    h("div", { class: "v" }, h("span", { class: "dot ok" }), t("sub_active")),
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
function go(route, id) { S.route = route; S.projectId = id || null; render(); }
async function doLogout() { await invoke("logout"); S.auth = { logged_in: false }; render(); }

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
    h("button", { class: d.kind === k ? "on" : "", onclick: (e) => { d.kind = k; [...seg.children].forEach((b) => b.classList.remove("on")); e.target.classList.add("on"); drawSrc(); } }, l === "src_file" ? t(l) : t(l))));
  async function pickFile() {
    const f = await T.dialog.open({ multiple: false, filters: [{ name: "Video / Audio", extensions: ["mp4", "mov", "mkv", "webm", "avi", "m4v", "mp3", "wav", "m4a", "aac", "flac", "ogg"] }] });
    if (f) { d.file = typeof f === "string" ? f : f.path; if (!d.name) d.name = d.file.split(/[\\/]/).pop().replace(/\.[^.]+$/, ""); nameInp.value = d.name; drawSrc(); }
  }
  drawSrc();
  const nameInp = h("input", { class: "input", placeholder: t("name_ph"), value: d.name, oninput: (e) => (d.name = e.target.value) });

  // til
  const langSel = h("select", { class: "input", onchange: (e) => { d.lang = e.target.value; localStorage.setItem("dubLang", d.lang); } },
    S.langs.map((l) => h("option", { value: l.code, selected: l.code === d.lang }, `${l.name} — ${l.english}`)));

  // ovozlar
  const vbox = h("div", {});
  const drawVoices = () => {
    vbox.replaceChildren();
    if (!S.hasKey) {
      vbox.append(h("div", { class: "notice" }, h("div", { class: "grow" }, h("b", {}, t("need_key")), h("span", { class: "muted small" }, t("need_key_sub"))),
        h("button", { class: "btn primary sm", onclick: () => go("settings") }, t("open_settings"))));
      return;
    }
    if (S.voicesErr) { vbox.append(h("div", { class: "err" }, errText(S.voicesErr)), h("button", { class: "btn sm", onclick: () => { S.voicesErr = null; S.voices = null; loadVoices().then(drawVoices); drawVoices(); } }, t("retry"))); return; }
    if (!S.voices) { vbox.append(h("div", { class: "row muted" }, h("div", { class: "spin" }), "…")); return; }
    vbox.append(h("div", { class: "voices" }, S.voices.map((v) => {
      const btn = h("button", { class: "play", title: "▶", onclick: async (e) => {
        e.stopPropagation();
        if (playing === v.name && audio) { audio.pause(); audio = null; playing = null; btn.replaceChildren(svg(I.play)); return; }
        if (audio) { audio.pause(); audio = null; document.querySelectorAll(".play").forEach((b) => b.replaceChildren(svg(I.play))); }
        btn.replaceChildren(h("div", { class: "spin" }));
        try {
          const path = await invoke("preview_voice", { voice: v.name, lang: d.lang });
          audio = new Audio(fileSrc(path)); playing = v.name;
          audio.onended = () => { btn.replaceChildren(svg(I.play)); playing = null; };
          await audio.play(); btn.replaceChildren(svg(I.pause));
        } catch (x) { btn.replaceChildren(svg(I.play)); toast(errText(x), true); }
      } }, svg(I.play));
      const card = h("div", { class: "voice" + (d.voice === v.name ? " on" : ""), onclick: () => {
        d.voice = v.name; localStorage.setItem("voice", v.name);
        vbox.querySelectorAll(".voice").forEach((x) => x.classList.remove("on")); card.classList.add("on");
      } },
        h("div", { class: "av" }, v.name.slice(0, 2)),
        h("div", { style: "min-width:0" }, h("div", { class: "nm" }, v.name),
          h("div", { class: "st" }, [v.gender === "f" ? t("female") : v.gender === "m" ? t("male") : null, styleName(v.style)].filter(Boolean).join(" · "))),
        btn);
      return card;
    })));
  };
  drawVoices();
  if (S.hasKey && !S.voices && !S.voicesErr) loadVoices().then(() => S.route === "new" && drawVoices());

  const startBtn = h("button", { class: "btn primary lg", onclick: start }, t("start"));
  async function start() {
    if (d.kind === "file" ? !d.file : !d.url) return toast(t("select_source"), true);
    if (!S.hasKey) return toast(t("E_NO_REPLICATE_KEY"), true);
    if (!d.voice) return toast(t("select_voice"), true);
    startBtn.disabled = true; startBtn.textContent = t("starting");
    try {
      const p = await invoke("create_project", { name: d.name, sourceKind: d.kind, source: d.kind === "file" ? d.file : d.url, targetLang: d.lang, voice: d.voice, keepBackground: d.keepBg });
      try { await invoke("start_project", { id: p.id }); }
      catch (x) { handleStartError(x); go("project", p.id); return; }
      S.draft = { ...d, file: null, url: "", name: "" };
      S.live[p.id] = { status: "running", progress: 0, stage: "transcribe" };
      go("project", p.id);
    } catch (x) { toast(errText(x), true); }
    finally { startBtn.disabled = false; startBtn.textContent = t("start"); }
  }

  wrap.append(
    h("div", { class: "card" }, h("h3", { style: "margin-bottom:14px" }, t("source")), seg, srcBody,
      h("div", { class: "field", style: "margin:18px 0 0" }, h("label", {}, t("name")), nameInp)),
    h("div", { class: "card" }, h("h3", {}, t("dub_lang")), h("p", { class: "desc" }, t("dub_lang_hint")), langSel),
    h("div", { class: "card" }, h("h3", {}, t("voice")), h("p", { class: "desc" }, t("voice_hint")), vbox),
    h("div", { class: "card" }, h("label", { class: "switch-row" },
      h("div", { class: "grow" }, h("h3", {}, t("keep_bg")), h("p", { class: "desc", style: "margin:0" }, t("keep_bg_hint"))),
      h("input", { type: "checkbox", class: "switch", checked: d.keepBg, onchange: (e) => { d.keepBg = e.target.checked; localStorage.setItem("keepBg", d.keepBg ? "1" : "0"); } }))),
    h("div", { class: "sticky-foot" }, startBtn));
  langSel.addEventListener("change", () => { if (audio) { audio.pause(); audio = null; } });
  return wrap;
}
async function loadVoices() {
  try { S.voices = await invoke("list_voices"); } catch (x) { S.voicesErr = x; }
}
function handleStartError(x) {
  const s = String(x);
  if (s.startsWith("SUB_")) subExpiredModal();
  else if (s === "SESSION_EXPIRED") { S.auth = { logged_in: false }; render(); toast(t("E_SESSION_EXPIRED"), true); }
  else toast(errText(x), true);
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

    const actions = h("div", { class: "row" });
    if (running) actions.append(h("button", { class: "btn", onclick: () => invoke("cancel_project", { id: p.id }) }, t("cancel")));
    else if (status !== "done") actions.append(h("button", { class: "btn primary", onclick: async () => {
      try { await invoke("start_project", { id: p.id }); S.live[p.id] = { status: "running", progress: p.progress, stage: p.stage }; draw(); }
      catch (x) { handleStartError(x); } } }, p.parts.length ? t("resume") : t("start")));
    if (!running) actions.append(h("button", { class: "btn ghost danger", onclick: () => modal({ title: t("delete_q"), text: t("delete_q2"),
      actions: [{ label: t("no") }, { label: t("delete"), cls: "primary", fn: async () => { await invoke("delete_project", { id: p.id }); go("projects"); } }] }) }, t("delete")));

    const STAGES = p.keep_background === false ? STAGES_ALL.filter((x) => x !== "separate") : STAGES_ALL;
    const si = STAGES.indexOf(stage === "part_done" ? "render" : stage);
    const out = [];
    out.push(h("button", { class: "back", onclick: () => go("projects") }, svg(I.back, 16), t("back")));
    out.push(head(p.name, `${langName(p.target_lang)} · ${p.voice}${p.keep_background === false ? " · " + t("no_bg") : ""}${p.duration_ms ? " · " + fmtTime(p.duration_ms) : ""}`, actions));

    // umumiy holat
    out.push(h("div", { class: "card" },
      h("div", { class: "row" }, statusBadge(status), h("div", { class: "grow muted small" }, running ? t("st_" + stage) || "" : ""), h("b", {}, Math.round(progress * 100) + "%")),
      h("div", { class: "bar big", style: "margin-top:12px" }, h("i", { style: `width:${progress * 100}%` })),
      running && h("div", { class: "stages" }, STAGES.map((s, i) => h("div", { class: "stage" + (i === si ? " on" : i < si ? " done" : "") }, h("i"), t("st_" + s)))),
      (live.error || p.error) && status === "error" && h("div", { class: "err", style: "margin-top:12px" }, errText(live.error || p.error))));

    // natija
    if (status === "done" && p.output) out.push(resultCard(p.output, t("result"), true));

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
              h("button", { class: "btn sm ghost", onclick: () => T.opener.revealItemInDir(pt.output) }, t("reveal")))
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
function resultCard(path, title) {
  return h("div", { class: "card result" },
    h("div", { class: "row" }, h("h3", { class: "grow" }, title),
      h("button", { class: "btn sm ghost", onclick: () => T.opener.revealItemInDir(path) }, t("reveal")),
      h("button", { class: "btn sm primary", onclick: async () => {
        const name = path.split(/[\\/]/).pop();
        const to = await T.dialog.save({ defaultPath: name, filters: [{ name: "MP4", extensions: ["mp4"] }] });
        if (to) { try { await invoke("export_file", { from: path, to }); toast(t("saved")); } catch (x) { toast(errText(x), true); } }
      } }, t("save_as"))),
    h("video", { src: fileSrc(path), controls: true }));
}

// ---------- sozlamalar
function settingsPage() {
  const wrap = h("div", { class: "page" }, head(t("settings_title")));
  const kInp = h("input", { class: "input", type: "password", placeholder: S.hasKey ? "r8_••••••••••••••••" : "r8_…", spellcheck: "false" });
  const kErr = h("div", { class: "err" });
  const saveBtn = h("button", { class: "btn primary", onclick: async () => {
    kErr.textContent = ""; if (!kInp.value.trim()) return;
    saveBtn.disabled = true;
    try { await invoke("set_replicate_key", { value: kInp.value }); S.hasKey = true; S.voices = null; S.voicesErr = null; toast(t("key_saved")); render(); }
    catch (x) { kErr.textContent = errText(String(x).split(":")[0]); }
    finally { saveBtn.disabled = false; }
  } }, t("key_save"));
  wrap.append(
    h("div", { class: "card" }, h("div", { class: "row" }, h("h3", { class: "grow" }, t("key_title")), S.hasKey && h("span", { class: "badge done" }, "● " + t("key_ok"))),
      h("p", { class: "desc" }, t("key_desc")),
      h("div", { class: "row" }, h("div", { class: "grow" }, kInp), saveBtn),
      kErr,
      h("div", { class: "row" },
        h("button", { class: "btn sm ghost", onclick: () => openUrl("https://replicate.com/account/api-tokens") }, svg(I.link, 14), t("key_get")),
        S.hasKey && h("button", { class: "btn sm ghost danger", onclick: async () => { await invoke("remove_replicate_key"); S.hasKey = false; S.voices = null; render(); } }, t("key_remove")))),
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
async function refreshKey() { S.hasKey = await invoke("has_replicate_key"); }

T.event.listen("progress", (e) => {
  const v = e.payload;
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
  await refreshKey();
  const running = await invoke("running_project");
  if (running) S.live[running] = { status: "running" };
  root.replaceChildren(h("div", { style: "height:100%;display:grid;place-items:center" }, h("div", { class: "spin" })));
  try { S.auth = await invoke("auth_status"); } catch { S.auth = { logged_in: false }; }
  render();
  // obuna holatini vaqti-vaqti bilan yangilash
  setInterval(async () => { if (S.auth && S.auth.logged_in) { try { const a = await invoke("auth_status"); const changed = JSON.stringify(a) !== JSON.stringify(S.auth); S.auth = a; if (changed && S.route !== "new") render(); } catch {} } }, 5 * 60 * 1000);
})();

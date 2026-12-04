// Zaxira manzil: asosiy server PythonAnywhere'da. Bu Worker ilova so'rovlarini (/api/*) o'shanga uzatadi.
// Ma'lumotlar faqat PythonAnywhere bazasida — bu yerda hech narsa saqlanmaydi.
const UPSTREAM = "https://ammorby.pythonanywhere.com";
const PASS = ["authorization", "x-device-id", "content-type", "user-agent"];

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    if (!url.pathname.startsWith("/api/")) return new Response("Dublix", { status: 200 });
    const headers = new Headers();
    for (const h of PASS) { const v = req.headers.get(h); if (v) headers.set(h, v); }
    headers.set("x-client-ip", req.headers.get("cf-connecting-ip") || "?");
    headers.set("x-relay-key", env.RELAY_KEY || "");
    const body = req.method === "GET" ? undefined : await req.arrayBuffer();
    let last = null;
    for (const wait of [0, 1000, 2000]) {
      if (wait) await new Promise((r) => setTimeout(r, wait));
      try {
        const r = await fetch(UPSTREAM + url.pathname, { method: req.method, headers, body });
        if (r.status >= 500 && wait < 2000) { last = r; continue; }
        return new Response(r.body, { status: r.status, headers: { "content-type": r.headers.get("content-type") || "application/json" } });
      } catch (e) { last = null; }
    }
    return last || new Response(JSON.stringify({ ok: false, error: "upstream_unreachable" }), { status: 502, headers: { "content-type": "application/json" } });
  },
};

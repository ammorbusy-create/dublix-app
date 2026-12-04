// Frontend'ni yig'adi (minify) va ilova ichiga qo'shiladiganlarni tayyorlaydi: ffmpeg, yt-dlp, whisper-cli, ONNX Runtime, vokal modeli.
// Ishlatish: node scripts/prepare-assets.mjs [--placeholder]   (--placeholder: faqat kompilyatsiyani tekshirish uchun bo'sh fayllar)
import { build } from "esbuild";
import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { createHash } from "node:crypto";
import { gunzipSync } from "node:zlib";

const ORT_VERSION = "1.23.2";
const WHISPER_TAG = "v1.9.6";
const MODEL_SHA256 = "ce74ef3b6a6024ce44211a07be9cf8bc6d87728cc852a68ab34eb8e58cde9c8b";

const require = createRequire(import.meta.url);
const root = path.resolve(import.meta.dirname, "..");
const dist = path.join(root, "dist");
const bins = path.join(root, "src-tauri", "binaries");
const placeholder = process.argv.includes("--placeholder");

// ---------- 1. Frontend ----------
fs.rmSync(dist, { recursive: true, force: true });
fs.mkdirSync(path.join(dist, "fonts"), { recursive: true });
await build({
  entryPoints: [path.join(root, "ui/app.js")],
  outfile: path.join(dist, "app.js"),
  bundle: true, minify: true, format: "iife", target: "es2020", legalComments: "none", sourcemap: false,
});
await build({
  entryPoints: [path.join(root, "ui/styles.css")],
  outfile: path.join(dist, "styles.css"),
  bundle: true, minify: true, external: ["fonts/*"], legalComments: "none",
});
fs.copyFileSync(path.join(root, "ui/index.html"), path.join(dist, "index.html"));
const fontDir = path.join(root, "node_modules/@fontsource-variable/inter/files");
for (const f of ["inter-latin-wght-normal.woff2", "inter-cyrillic-wght-normal.woff2"]) {
  fs.copyFileSync(path.join(fontDir, f), path.join(dist, "fonts", f));
}

// ---------- 2. Sidecar dasturlar ----------
function hostTriple() {
  if (process.env.TAURI_ENV_TARGET_TRIPLE) return process.env.TAURI_ENV_TARGET_TRIPLE;
  const m = /host: (.+)/.exec(execSync("rustc -vV").toString());
  return m[1].trim();
}
const triple = hostTriple();
const exe = triple.includes("windows") ? ".exe" : "";
fs.mkdirSync(bins, { recursive: true });
const target = (n) => path.join(bins, `${n}-${triple}${exe}`);

// Tarmoq uzilsa (CI'da ba'zan "other side closed") 5 martagacha qayta urinadi
async function fetchRetry(url, opts) {
  for (let i = 1; ; i++) {
    try {
      const r = await fetch(url, { redirect: "follow", ...opts });
      if (!r.ok) throw new Error(`${url} -> ${r.status}`);
      return Buffer.from(await r.arrayBuffer());
    } catch (e) {
      if (i >= 5) throw e;
      console.log(`yuklab bo'lmadi (${e.message}), ${i * 10} s dan keyin qayta urinish ${i + 1}/5`);
      await new Promise((ok) => setTimeout(ok, i * 10000));
    }
  }
}
async function download(url, dest) {
  fs.writeFileSync(dest, await fetchRetry(url));
  fs.chmodSync(dest, 0o755);
}

const res = path.join(root, "src-tauri", "resources");
fs.mkdirSync(res, { recursive: true });
const ortName = triple.includes("windows") ? "onnxruntime.dll" : triple.includes("apple") ? "libonnxruntime.dylib" : "libonnxruntime.so";

if (placeholder) {
  for (const n of ["ffmpeg", "yt-dlp", "whisper-cli"]) if (!fs.existsSync(target(n))) fs.writeFileSync(target(n), "");
  for (const n of ["vocals.onnx", ortName, "silero-vad.bin"]) if (!fs.existsSync(path.join(res, n))) fs.writeFileSync(path.join(res, n), "");
} else {
  // ffmpeg: maqsad arxitektura uchun tayyor build (ffmpeg-static loyihasi relizlaridan)
  if (!fs.existsSync(target("ffmpeg")) || fs.statSync(target("ffmpeg")).size < 1000) {
    const plat = triple.includes("windows") ? "win32-x64" : triple.startsWith("aarch64-apple") ? "darwin-arm64"
      : triple.startsWith("x86_64-apple") ? "darwin-x64" : triple.startsWith("aarch64") ? "linux-arm64" : "linux-x64";
    const tag = require("ffmpeg-static/package.json")["ffmpeg-static"]["binary-release-tag"];
    const gz = await fetchRetry(`https://github.com/eugeneware/ffmpeg-static/releases/download/${tag}/ffmpeg-${plat}.gz`);
    fs.writeFileSync(target("ffmpeg"), gunzipSync(gz));
    fs.chmodSync(target("ffmpeg"), 0o755);
  }
  // yt-dlp
  if (!fs.existsSync(target("yt-dlp")) || fs.statSync(target("yt-dlp")).size < 1000) {
    const asset = triple.includes("windows") ? "yt-dlp.exe" : triple.includes("apple") ? "yt-dlp_macos" : "yt-dlp_linux";
    await download(`https://github.com/yt-dlp/yt-dlp/releases/latest/download/${asset}`, target("yt-dlp"));
  }
  // whisper-cli (whisper.cpp, manbadan; maqsad arxitektura uchun) + Silero VAD modeli (repo ichida)
  const wcache = path.join(root, ".cache", "whisper-bin", WHISPER_TAG, triple);
  if ((!fs.existsSync(target("whisper-cli")) || fs.statSync(target("whisper-cli")).size < 100000) && fs.existsSync(path.join(wcache, "whisper-cli" + exe))) {
    fs.copyFileSync(path.join(wcache, "whisper-cli" + exe), target("whisper-cli"));
    fs.chmodSync(target("whisper-cli"), 0o755);
    fs.copyFileSync(path.join(wcache, "silero-vad.bin"), path.join(res, "silero-vad.bin"));
  }
  if (!fs.existsSync(target("whisper-cli")) || fs.statSync(target("whisper-cli")).size < 100000) {
    const src = path.join(root, ".cache", "whisper.cpp-" + WHISPER_TAG);
    if (!fs.existsSync(path.join(src, "CMakeLists.txt"))) {
      fs.rmSync(src, { recursive: true, force: true });
      execSync(`git clone -q --depth 1 --branch ${WHISPER_TAG} https://github.com/ggml-org/whisper.cpp "${src}"`, { stdio: "inherit" });
    }
    const bdir = path.join(src, "build-" + triple);
    const flags = ["-DCMAKE_BUILD_TYPE=Release", "-DBUILD_SHARED_LIBS=OFF", "-DWHISPER_BUILD_TESTS=OFF", "-DWHISPER_BUILD_SERVER=OFF",
      "-DGGML_NATIVE=OFF", "-DWHISPER_SDL2=OFF", "-DWHISPER_CURL=OFF", "-DGGML_OPENMP=OFF"];
    if (triple.startsWith("x86_64")) flags.push("-DGGML_AVX=ON", "-DGGML_AVX2=ON", "-DGGML_FMA=ON", "-DGGML_F16C=ON");
    if (triple.includes("apple")) {
      flags.push("-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0", `-DCMAKE_OSX_ARCHITECTURES=${triple.startsWith("aarch64") ? "arm64" : "x86_64"}`);
      // Apple Silicon: Metal (GPU) tezlashtirish, shader ichiga joylanadi. Intel Mac: faqat CPU (eski GPU'larda xatosiz)
      flags.push(triple.startsWith("aarch64") ? "-DGGML_METAL=ON" : "-DGGML_METAL=OFF", "-DGGML_METAL_EMBED_LIBRARY=ON");
    }
    if (triple.includes("windows")) flags.push("-DCMAKE_POLICY_DEFAULT_CMP0091=NEW", "-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded");
    execSync(`cmake -S "${src}" -B "${bdir}" ${flags.join(" ")}`, { stdio: "inherit" });
    execSync(`cmake --build "${bdir}" --config Release --target whisper-cli -j 4`, { stdio: "inherit" });
    const built = [path.join(bdir, "bin", "Release", "whisper-cli.exe"), path.join(bdir, "bin", "whisper-cli" + exe)].find((f) => fs.existsSync(f));
    if (!built) throw new Error("whisper-cli yig'ilmadi");
    fs.copyFileSync(built, target("whisper-cli"));
    fs.chmodSync(target("whisper-cli"), 0o755);
    const vad = path.join(src, "models", "for-tests-silero-v6.2.0-ggml.bin");
    fs.copyFileSync(vad, path.join(res, "silero-vad.bin"));
    fs.mkdirSync(wcache, { recursive: true });
    fs.copyFileSync(built, path.join(wcache, "whisper-cli" + exe));
    fs.copyFileSync(vad, path.join(wcache, "silero-vad.bin"));
  }
  if (!fs.existsSync(path.join(res, "silero-vad.bin"))) {
    const vad = path.join(root, ".cache", "whisper.cpp-" + WHISPER_TAG, "models", "for-tests-silero-v6.2.0-ggml.bin");
    if (fs.existsSync(vad)) fs.copyFileSync(vad, path.join(res, "silero-vad.bin"));
  }
  // MDX-Net vokal modeli (UVR Kim_Vocal_2)
  const model = path.join(res, "vocals.onnx");
  if (!fs.existsSync(model) || fs.statSync(model).size < 1e6) {
    await download("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/Kim_Vocal_2.onnx", model);
  }
  const hash = createHash("sha256").update(fs.readFileSync(model)).digest("hex");
  if (hash !== MODEL_SHA256) throw new Error("vocals.onnx: sha256 mos emas " + hash);
  // ONNX Runtime (rasmiy PyPI paketidan). Har bir arxitektura uchun alohida keshlanadi:
  // bir kompyuterda bir nechta arxitektura ketma-ket yig'ilsa, noto'g'ri fayl tushib qolmasin.
  const ortPath = path.join(res, ortName);
  const cacheDir = path.join(root, ".cache", "ort", triple);
  const cached = path.join(cacheDir, ortName);
  if (!fs.existsSync(cached) || fs.statSync(cached).size < 1e6) {
    fs.mkdirSync(cacheDir, { recursive: true });
    const tag = triple.includes("windows") ? "win_amd64" : triple.startsWith("aarch64-apple") ? "macosx_13_0_arm64"
      : triple.startsWith("x86_64-apple") ? "macosx_13_0_x86_64" : "manylinux_2_27_x86_64";
    const meta = JSON.parse((await fetchRetry(`https://pypi.org/pypi/onnxruntime/${ORT_VERSION}/json`)).toString());
    const wheel = meta.urls.find((u) => u.filename.includes("-cp312-") && u.filename.includes(tag));
    if (!wheel) throw new Error("onnxruntime wheel topilmadi: " + tag);
    const whl = path.join(cacheDir, "ort.whl");
    await download(wheel.url, whl);
    const want = triple.includes("windows") ? "onnxruntime/capi/onnxruntime.dll"
      : triple.includes("apple") ? `onnxruntime/capi/libonnxruntime.${ORT_VERSION}.dylib` : `onnxruntime/capi/libonnxruntime.so.${ORT_VERSION}`;
    const py = process.platform === "win32" ? "python" : "python3";
    execSync(`${py} -c "import zipfile,sys; z=zipfile.ZipFile(sys.argv[1]); open(sys.argv[3],'wb').write(z.read(sys.argv[2]))" "${whl}" "${want}" "${cached}"`, { stdio: "inherit" });
    fs.rmSync(whl);
  }
  fs.copyFileSync(cached, ortPath);
}
// Windows: ONNX Runtime uchun Microsoft C++ runtime fayllari (ilova yoniga qo'yiladi; VC++ Redistributable o'rnatish shart bo'lmaydi)
if (triple.includes("windows")) {
  const redist = path.join(root, "src-tauri", "redist");
  fs.mkdirSync(redist, { recursive: true });
  for (const dll of ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"]) {
    const dst = path.join(redist, dll);
    if (placeholder) { if (!fs.existsSync(dst)) fs.writeFileSync(dst, ""); continue; }
    fs.copyFileSync(path.join(process.env.SystemRoot || "C:\\Windows", "System32", dll), dst);
  }
}
console.log("tayyor:", triple, placeholder ? "(placeholder)" : "");

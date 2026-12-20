#!/usr/bin/env node
// Pack Bevy wasm artifacts into a WeChat mini game package by driving the
// browser packager at https://export-bevy-to-wechat.tangbe.me/ via CDP.
//
// Usage:
//   node pack.mjs --manifest <Cargo.toml> --glue <game_wasm.js> --wasm <game_wasm_bg.wasm>
//                 [--assets <assets dir>] [--appid <id>] [--out <minigame.zip>]
//                 [--unzip <dir>] [--headful] [--timeout <ms>]
//
// Requires Node 18+ (global fetch + WebSocket). No npm dependencies.

import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";

const PACKAGER_URL = "https://export-bevy-to-wechat.tangbe.me/";
const log = (...a) => console.error("[pack]", ...a);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function parseArgs(argv) {
  const out = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (!a.startsWith("--")) continue;
    const key = a.slice(2);
    if (key === "headful" || key === "no-unzip") {
      out[key] = true;
      continue;
    }
    const val = argv[i + 1];
    if (val === undefined || val.startsWith("--")) throw new Error(`missing value for --${key}`);
    out[key] = val;
    i++;
  }
  return out;
}

function findBrowser() {
  const envPath = process.env.BROWSER_PATH;
  if (envPath && existsSync(envPath)) return envPath;
  const candidates = [];
  if (process.platform === "win32") {
    const pf = process.env["ProgramFiles"] || "C:\\Program Files";
    const pf86 = process.env["ProgramFiles(x86)"] || "C:\\Program Files (x86)";
    const local = process.env["LOCALAPPDATA"] || "";
    candidates.push(
      path.join(pf86, "Microsoft/Edge/Application/msedge.exe"),
      path.join(pf, "Microsoft/Edge/Application/msedge.exe"),
      path.join(pf, "Google/Chrome/Application/chrome.exe"),
      path.join(pf86, "Google/Chrome/Application/chrome.exe"),
      path.join(local, "Google/Chrome/Application/chrome.exe"),
      path.join(local, "Microsoft/Edge/Application/msedge.exe"),
    );
  } else if (process.platform === "darwin") {
    candidates.push(
      "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
      "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
      "/Applications/Chromium.app/Contents/MacOS/Chromium",
    );
  } else {
    for (const name of ["google-chrome", "google-chrome-stable", "microsoft-edge", "chromium", "chromium-browser"]) {
      const r = spawnSync("which", [name], { encoding: "utf8" });
      if (r.status === 0 && r.stdout.trim()) candidates.push(r.stdout.trim());
    }
  }
  for (const c of candidates) if (c && existsSync(c)) return c;
  throw new Error("No Edge/Chrome browser found. Set BROWSER_PATH to a Chromium-based browser executable.");
}

function psQuote(s) {
  return "'" + s.replace(/'/g, "''") + "'";
}

function zipDirectory(dir, zipPath) {
  if (process.platform === "win32") {
    const cmd = `$ErrorActionPreference='Stop'; Compress-Archive -Path ${psQuote(dir + "\\*")} -DestinationPath ${psQuote(zipPath)} -Force`;
    const r = spawnSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", cmd], { encoding: "utf8" });
    if (r.status !== 0) throw new Error(`Compress-Archive failed: ${r.stderr || r.stdout}`);
  } else {
    const r = spawnSync("zip", ["-r", "-q", zipPath, "."], { cwd: dir, encoding: "utf8" });
    if (r.status !== 0) throw new Error(`zip failed: ${r.stderr || r.stdout}`);
  }
}

function unzipTo(zipPath, destDir) {
  mkdirSync(destDir, { recursive: true });
  if (process.platform === "win32") {
    const cmd = `$ErrorActionPreference='Stop'; Expand-Archive -LiteralPath ${psQuote(zipPath)} -DestinationPath ${psQuote(destDir)} -Force`;
    const r = spawnSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", cmd], { encoding: "utf8" });
    if (r.status !== 0) throw new Error(`Expand-Archive failed: ${r.stderr || r.stdout}`);
  } else {
    const r = spawnSync("unzip", ["-o", "-q", zipPath, "-d", destDir], { encoding: "utf8" });
    if (r.status !== 0) throw new Error(`unzip failed: ${r.stderr || r.stdout}`);
  }
}

class CDP {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.id = 0;
    this.pending = new Map();
  }
  open() {
    return new Promise((res, rej) => {
      this.ws.onopen = () => res();
      this.ws.onerror = (e) => rej(new Error("CDP websocket error: " + (e.message || "connect failed")));
      this.ws.onmessage = (ev) => {
        const m = JSON.parse(ev.data);
        if (m.id && this.pending.has(m.id)) {
          const { res, rej } = this.pending.get(m.id);
          this.pending.delete(m.id);
          if (m.error) rej(new Error(`${m.error.message || "CDP error"} (${m.error.code})`));
          else res(m.result);
        }
      };
    });
  }
  send(method, params = {}) {
    const id = ++this.id;
    this.ws.send(JSON.stringify({ id, method, params }));
    return new Promise((res, rej) => this.pending.set(id, { res, rej }));
  }
  async eval(expression, { awaitPromise = true, returnByValue = true } = {}) {
    const r = await this.send("Runtime.evaluate", { expression, awaitPromise, returnByValue, userGesture: true });
    if (r.exceptionDetails) {
      const desc = r.exceptionDetails.exception?.description || r.exceptionDetails.text || "evaluation failed";
      throw new Error(`page eval error: ${desc}`);
    }
    return r.result.value;
  }
  async waitFor(expression, timeoutMs, label, intervalMs = 400) {
    const start = Date.now();
    let last;
    while (Date.now() - start < timeoutMs) {
      try {
        last = await this.eval(expression);
        if (last) return last;
      } catch {
        // page may be mid-navigation
      }
      await sleep(intervalMs);
    }
    throw new Error(`timed out waiting for ${label || expression} after ${timeoutMs}ms`);
  }
  async setFile(selectorExpr, filePath) {
    const r = await this.send("Runtime.evaluate", { expression: selectorExpr, returnByValue: false });
    const objectId = r.result?.objectId;
    if (!objectId) throw new Error(`file input not found: ${selectorExpr}`);
    await this.send("DOM.setFileInputFiles", { files: [filePath], objectId });
  }
  async realClick(selectorExpr) {
    const rect = await this.eval(`(() => { const el = ${selectorExpr}; if (!el) return null; el.scrollIntoView({block:"center"}); const r = el.getBoundingClientRect(); return {x:r.x,y:r.y,w:r.width,h:r.height}; })()`);
    if (!rect) throw new Error(`element not found for click: ${selectorExpr}`);
    const x = rect.x + rect.w / 2;
    const y = rect.y + rect.h / 2;
    await this.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
    await this.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
    await this.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
  }
  close() {
    try {
      this.ws.close();
    } catch {}
  }
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  for (const req of ["manifest", "glue", "wasm"]) {
    if (!args[req]) throw new Error(`missing --${req}\nUsage: node pack.mjs --manifest <Cargo.toml> --glue <game_wasm.js> --wasm <game_wasm_bg.wasm> [--assets <dir>] [--appid <id>] [--out <minigame.zip>] [--unzip <dir>]`);
  }
  const manifest = path.resolve(args.manifest);
  const glue = path.resolve(args.glue);
  const wasm = path.resolve(args.wasm);
  for (const [name, file] of [["manifest", manifest], ["glue", glue], ["wasm", wasm]]) {
    if (!existsSync(file)) throw new Error(`--${name} file not found: ${file}`);
  }
  const gameDir = path.dirname(manifest);
  const outZip = path.resolve(args.out || path.join(gameDir, "minigame.zip"));
  const unzipDir = args.unzip ? path.resolve(args.unzip) : null;
  const timeoutMs = Number(args.timeout || 300000);
  const headful = Boolean(args.headful);

  let tmpAssetsZip = null;
  const assetsDir = args.assets ? path.resolve(args.assets) : null;
  if (assetsDir) {
    if (!existsSync(assetsDir) || !statSync(assetsDir).isDirectory()) {
      throw new Error(`--assets directory not found: ${assetsDir}`);
    }
    const entries = readdirSync(assetsDir);
    if (entries.length > 0) {
      tmpAssetsZip = path.join(os.tmpdir(), `wxpack-assets-${process.pid}.zip`);
      log(`zipping assets ${assetsDir}`);
      zipDirectory(assetsDir, tmpAssetsZip);
    } else {
      log("assets dir is empty; skipping assets upload");
    }
  }

  const browser = findBrowser();
  const profileDir = mkdtempSync(path.join(os.tmpdir(), "wxpack-profile-"));
  const port = 9400 + Math.floor(Math.random() * 400);
  const launchArgs = [
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${profileDir}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--window-size=1440,1100",
    headful ? "--new-window" : "--headless=new",
    "--disable-gpu",
    PACKAGER_URL,
  ];
  if (!headful) launchArgs.splice(launchArgs.indexOf("--disable-gpu") + 1, 0, "--hide-scrollbars");
  log(`launching ${browser} (port ${port})`);
  const proc = spawn(browser, launchArgs, { stdio: "ignore" });
  proc.on("error", (e) => log("browser spawn error:", e.message));

  let cdp = null;
  let exitCode = 0;
  try {
    // wait for CDP endpoint
    let version = null;
    for (let i = 0; i < 60; i++) {
      try {
        const r = await fetch(`http://127.0.0.1:${port}/json/version`);
        if (r.ok) {
          version = await r.json();
          break;
        }
      } catch {}
      await sleep(500);
    }
    if (!version) throw new Error("browser CDP endpoint did not come up");

    let pageTarget = null;
    for (let i = 0; i < 40; i++) {
      const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      pageTarget = list.find((t) => t.type === "page" && t.url.startsWith("https://export-bevy-to-wechat.tangbe.me")) || list.find((t) => t.type === "page");
      if (pageTarget) break;
      await sleep(250);
    }
    if (!pageTarget) throw new Error("packager page target not found");

    cdp = new CDP(pageTarget.webSocketDebuggerUrl);
    await cdp.open();
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");

    // Wait for the SPA (wasm init) to render the export button.
    await cdp.waitFor(`(() => { const b = document.querySelector("button.primary.big"); return !!b; })()`, 60000, "packager app to render");
    log("packager UI ready");

    // 1. Import Cargo.toml to prefill config from [package.metadata.wxminigame].
    await cdp.setFile(`document.querySelector('input[type=file][accept=".toml"]')`, manifest);
    await sleep(600);

    // 2. Upload glue and wasm.
    await cdp.setFile(`[...document.querySelectorAll('input[type=file]')].find(i => i.accept === ".js" && !i.multiple)`, glue);
    await sleep(300);
    await cdp.setFile(`document.querySelector('input[type=file][accept=".wasm"]')`, wasm);
    await cdp.waitFor(`!!document.querySelector(".file-summary.ok")`, 60000, "glue and wasm to be accepted");
    log("glue + wasm uploaded");

    // 3. Assets zip (second .zip input in the page is the assets zip).
    if (tmpAssetsZip) {
      await cdp.setFile(`[...document.querySelectorAll('input[type=file][accept=".zip"]')][1]`, tmpAssetsZip);
      const zipName = path.basename(tmpAssetsZip);
      await cdp.waitFor(`document.body.innerText.includes(${JSON.stringify(zipName)})`, 60000, "assets zip to be accepted");
      log("assets uploaded");
    }

    // 4. Optional AppID override.
    if (args.appid) {
      const val = await cdp.eval(`(() => {
        const label = [...document.querySelectorAll("label.field")].find(l => l.textContent.trim().startsWith("AppID"));
        if (!label) return null;
        const input = label.querySelector("input");
        const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
        setter.call(input, ${JSON.stringify(String(args.appid))});
        input.dispatchEvent(new Event("input", { bubbles: true }));
        input.dispatchEvent(new Event("change", { bubbles: true }));
        return input.value;
      })()`);
      if (val === null) throw new Error("AppID field not found on packager page");
      log("appid set to", val);
    }

    // 5. Surface any validation errors before exporting.
    const errors = await cdp.eval(`(() => {
      const list = document.querySelector(".error-list");
      const errs = list ? [...list.querySelectorAll("li")].map(li => li.textContent.trim()) : [];
      const btn = document.querySelector("button.primary.big");
      return JSON.stringify({ errs, disabled: !btn || btn.disabled });
    })()`);
    const state = JSON.parse(errors);
    if (state.errs.length > 0) throw new Error("packager validation errors: " + state.errs.join("; "));
    if (state.disabled) throw new Error("export button is disabled (missing artifacts or invalid config)");

    // 6. Click export and wait for the minigame.zip link or an error panel.
    log("packing (browser Brotli compression, this can take a while)…");
    await cdp.realClick(`document.querySelector("button.primary.big")`);
    const started = Date.now();
    let phase = "running";
    while (Date.now() - started < timeoutMs) {
      const s = await cdp.eval(`(() => {
        if (document.querySelector('a[download="minigame.zip"]')) return "done";
        const err = document.querySelector(".error-panel");
        if (err) return "error: " + err.innerText.replace(/\\s+/g, " ").slice(0, 600);
        return "running";
      })()`);
      if (s === "done") phase = "done";
      else if (typeof s === "string" && s.startsWith("error:")) {
        throw new Error("packager reported: " + s.slice("error:".length).trim());
      }
      if (phase === "done") break;
      if (Math.floor((Date.now() - started) / 10000) !== Math.floor((Date.now() - started - 400) / 10000)) {
        log(`  still packing… ${Math.round((Date.now() - started) / 1000)}s`);
      }
      await sleep(400);
    }
    if (phase !== "done") throw new Error(`packing did not finish within ${timeoutMs}ms (try --timeout or --headful)`);
    log(`packing finished in ${Math.round((Date.now() - started) / 1000)}s`);

    // 7. Pull the zip bytes out of the page (chunked base64 to keep CDP messages small).
    const totalLen = await cdp.eval(`(async () => {
      const a = document.querySelector('a[download="minigame.zip"]');
      const buf = new Uint8Array(await (await fetch(a.href)).arrayBuffer());
      let s = "";
      const chunk = 0x8000;
      for (let i = 0; i < buf.length; i += chunk) s += String.fromCharCode.apply(null, buf.subarray(i, i + chunk));
      window.__wxPackB64 = btoa(s);
      return window.__wxPackB64.length;
    })()`);
    const parts = [];
    const step = 2_000_000;
    for (let start = 0; start < totalLen; start += step) {
      const part = await cdp.eval(`window.__wxPackB64.slice(${start}, ${start + step})`);
      parts.push(part);
    }
    await cdp.eval(`window.__wxPackB64 = null; true`);
    const zipBuf = Buffer.from(parts.join(""), "base64");

    // Sanity check: zip local file header "PK\x03\x04".
    if (zipBuf.length < 4 || zipBuf[0] !== 0x50 || zipBuf[1] !== 0x4b) {
      throw new Error("retrieved data is not a zip file");
    }
    mkdirSync(path.dirname(outZip), { recursive: true });
    writeFileSync(outZip, zipBuf);
    log(`wrote ${outZip} (${zipBuf.length} bytes)`);

    // Grab the size report text for the summary.
    const reportText = await cdp.eval(`(() => { const p = document.querySelector(".result-panel"); return p ? p.innerText.replace(/\\s+/g, " ").slice(0, 800) : ""; })()`);

    let unzippedFiles = null;
    if (unzipDir) {
      unzipTo(outZip, unzipDir);
      const list = [];
      const walk = (d, prefix) => {
        for (const name of readdirSync(d)) {
          const full = path.join(d, name);
          const rel = prefix ? `${prefix}/${name}` : name;
          if (statSync(full).isDirectory()) walk(full, rel);
          else list.push({ path: rel, size: statSync(full).size });
        }
      };
      walk(unzipDir, "");
      unzippedFiles = list;
      if (!list.some((f) => f.path === "game.json")) {
        throw new Error("unexpected package layout: game.json missing after unzip");
      }
      log(`unzipped to ${unzipDir}`);
    }

    console.log(
      JSON.stringify(
        {
          ok: true,
          zip: outZip,
          bytes: zipBuf.length,
          unzipped: unzipDir,
          files: unzippedFiles,
          report: reportText,
        },
        null,
        2,
      ),
    );
  } catch (err) {
    exitCode = 1;
    console.error("[pack] ERROR:", err.message);
  } finally {
    if (cdp) {
      try {
        await Promise.race([cdp.send("Browser.close"), sleep(1500)]);
      } catch {}
      cdp.close();
    }
    try {
      proc.kill();
    } catch {}
    await sleep(600);
    for (const p of [profileDir, tmpAssetsZip]) {
      if (!p) continue;
      try {
        rmSync(p, { recursive: true, force: true });
      } catch {}
    }
  }
  process.exit(exitCode);
}

main();

// Records the README's demo (docs/images/demo.gif) from the web app's built-in demo data, on a phone-sized
// screen: start an agent, answer its question, see the app in the sandbox's browser. Frames are what the page
// paints (CDP screencast), with their times; scripts/readme-demo-gif.py turns them into the GIF.
// Needs Node 22+ and chromium on PATH, and web/dist served somewhere (python3 -m http.server -d web/dist 8095).
//   node scripts/readme-demo.mjs "http://127.0.0.1:8095/?demo=agents" target/readme-demo
//   python3 -I scripts/readme-demo-gif.py target/readme-demo docs/images/demo.gif 432
import { spawn } from "node:child_process";
import fs from "node:fs";
const [appUrl, out] = process.argv.slice(2);
fs.mkdirSync(out, { recursive: true });
const prof = fs.mkdtempSync(`${(await import("node:os")).tmpdir()}/readme-demo-`);
const chrome = spawn("chromium", ["--headless=new", "--no-sandbox", "--disable-gpu", "--hide-scrollbars", "--remote-debugging-port=9555", "--window-size=390,844", "--force-device-scale-factor=2", `--user-data-dir=${prof}`, "about:blank"], { stdio: "ignore", detached: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let ws;
for (let i = 0; i < 60 && !ws; i++) {
	try { const p = (await (await fetch("http://127.0.0.1:9555/json")).json()).find((t) => t.type === "page"); if (p) ws = new WebSocket(p.webSocketDebuggerUrl); } catch {}
	if (!ws) await sleep(200);
}
if (ws.readyState !== 1) await new Promise((r) => (ws.onopen = r));
let id = 0; const pending = new Map(); const handlers = [];
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id && pending.has(d.id)) { pending.get(d.id)(d); pending.delete(d.id); } else handlers.forEach((h) => h(d)); };
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async (expr) => (await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true })).result?.result?.value;

// A Linux box often has no font with U+23BF (the "⎿" Claude Code draws); a phone has one. Draw "└" instead.
await send("Fetch.enable", { patterns: [{ urlPattern: "*.js", requestStage: "Response" }] });
handlers.push(async (d) => {
	if (d.method !== "Fetch.requestPaused") return;
	const { requestId, responseStatusCode, responseHeaders } = d.params;
	const body = await send("Fetch.getResponseBody", { requestId });
	let text = body.result.base64Encoded ? Buffer.from(body.result.body, "base64").toString("utf8") : body.result.body;
	text = text.replaceAll("⎿", "└").replaceAll("\\u23BF", "\\u2514").replaceAll("\\u23bf", "\\u2514");
	await send("Fetch.fulfillRequest", { requestId, responseCode: responseStatusCode, responseHeaders, body: Buffer.from(text).toString("base64") });
});

await send("Page.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
await send("Page.navigate", { url: appUrl });
await sleep(3000);

// A touch marker where each tap lands.
const marker = `(() => { if (window.__tap) return; window.__tap = (x, y) => { const d = document.createElement('div');
 d.style.cssText = 'position:fixed;z-index:2147483647;left:'+(x-22)+'px;top:'+(y-22)+'px;width:44px;height:44px;border-radius:50%;background:rgba(255,255,255,.35);border:2px solid rgba(255,255,255,.85);pointer-events:none;transition:transform .45s ease-out,opacity .45s ease-out';
 document.body.appendChild(d); requestAnimationFrame(() => { d.style.transform='scale(1.5)'; d.style.opacity='0'; }); setTimeout(() => d.remove(), 600); }; })()`;
const rectOf = async (js) => ev(`(() => { const e = (${js}); if (!e) return null; e.scrollIntoView({block:'nearest'}); const r = e.getBoundingClientRect(); return [r.x + r.width/2, r.y + r.height/2]; })()`);
const vis = `[...document.querySelectorAll('button,a,[role=option],textarea,input')].filter(b => b.getClientRects().length)`;
const lab = `(b => (b.getAttribute('aria-label') || b.textContent.trim()))`;
async function tap(js, label) {
	console.error("tap", label);
	const at = await rectOf(js);
	if (!at) throw new Error(`nothing to tap: ${label}`);
	await ev(marker); await ev(`window.__tap(${at[0]}, ${at[1]})`);
	await sleep(250);
	await send("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
	await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
}
const byLabel = (t, starts = false) => `${vis}.find(b => ${lab}(b)${starts ? `.startsWith(${JSON.stringify(t)})` : ` === ${JSON.stringify(t)}`})`;
async function type(text, ms = 45) { for (const ch of text) { await send("Input.insertText", { text: ch }); await sleep(ms); } }

// Record every frame the page paints, with its time.
const frames = [];
handlers.push((d) => {
	if (d.method !== "Page.screencastFrame") return;
	const n = frames.length;
	fs.writeFileSync(`${out}/f${String(n).padStart(4, "0")}.jpg`, Buffer.from(d.params.data, "base64"));
	frames.push(d.params.metadata.timestamp);
	send("Page.screencastFrameAck", { sessionId: d.params.sessionId });
});
await send("Page.startScreencast", { format: "jpeg", quality: 92, maxWidth: 780, maxHeight: 1688, everyNthFrame: 1 });
await sleep(1800);

// 1. Start an agent from the phone.
await tap(byLabel("New agent"), "new agent");
await sleep(900);
await tap(`${vis}.find(b => b.tagName === 'TEXTAREA')`, "prompt");
await type("Migrate the billing tables to integer cents");
await sleep(400);
await tap(byLabel("Add repository", true), "add repository");
await sleep(400);
await tap(`${vis}.find(b => b.tagName === 'INPUT' && (b.placeholder || '').startsWith('Search your repositories'))`, "repo search");
await type("api", 90);
await sleep(700);
await tap(`${vis}.filter(b => b.getAttribute('role') === 'option').find(b => b.textContent.includes('api-server')) || ${vis}.find(b => b.getAttribute('role') === 'option')`, "repo option");
await sleep(700);
await tap(byLabel("Start agent", true), "start");
await sleep(5200);

// 2. Answer its question.
await tap(`document.querySelector('.xterm-screen') || document.querySelector('.xterm')`, "terminal");
await sleep(500);
await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" });
await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
await sleep(3200);

// 3. See the app it built, in the sandbox's browser.
await tap(byLabel("More"), "more");
await sleep(700);
await tap(byLabel("Browser"), "browser");
await sleep(1200);
await tap(byLabel("Start the browser"), "start the browser");
await sleep(3500);

await send("Page.stopScreencast");
await sleep(300);
fs.writeFileSync(`${out}/timing.json`, JSON.stringify(frames));
console.log(`${frames.length} frames over ${(frames.at(-1) - frames[0]).toFixed(1)} s`);
ws.close();
// Chromium's helper processes outlive the browser and keep writing to the profile, so the whole process group
// (detached above) is stopped, and the profile removed once none of it is left.
process.kill(-chrome.pid, "SIGTERM");
const groupAlive = () => { try { process.kill(-chrome.pid, 0); return true; } catch { return false; } };
for (let i = 0; i < 100 && groupAlive(); i++) await sleep(100);
fs.rmSync(prof, { recursive: true, force: true });

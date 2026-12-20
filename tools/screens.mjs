// Captures the screenshots used by docs/: node tools/screens.mjs http://127.0.0.1:8080 admin 'password' docs/img
import { spawn } from "node:child_process";
import { writeFileSync, mkdirSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
const [base, user, pass, out = "docs/img"] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const port = 9600 + Math.floor(Math.random() * 300);
const chrome = spawn("chromium", ["--headless=new", "--no-sandbox", "--disable-gpu", `--remote-debugging-port=${port}`, `--user-data-dir=${mkdtempSync(join(tmpdir(), "argus-shots-"))}`, "--window-size=1600,1000", "about:blank"], { stdio: "ignore" });
const sleep = ms => new Promise(r => setTimeout(r, ms));
let ws, id = 0; const pend = new Map();
for (let i = 0; i < 50; i++) { try { const t = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(x => x.type === "page"); if (t) { ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((o, k) => { ws.onopen = o; ws.onerror = k; }); break; } } catch {} await sleep(200); }
ws.onmessage = e => { const m = JSON.parse(e.data); if (m.id && pend.has(m.id)) { pend.get(m.id)(m); pend.delete(m.id); } };
const send = (method, params = {}) => new Promise(r => { const i = ++id; pend.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async x => (await send("Runtime.evaluate", { expression: x, awaitPromise: true, returnByValue: true })).result?.result?.value;
const size = (w, h, mobile = false) => send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile });
const shot = async name => { await sleep(900); writeFileSync(join(out, name + ".png"), Buffer.from((await send("Page.captureScreenshot", { format: "png" })).result.data, "base64")); console.log(name); };
const nav = async v => { await ev(`document.querySelector('#nav [data-v="${v}"]').click()`); await sleep(2200); };
await size(1600, 1000);
await send("Page.navigate", { url: base }); await sleep(2500);
await shot("01-connexion");
await ev(`fetch("/api/login",{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify({user:${JSON.stringify(user)},password:${JSON.stringify(pass)}})})`);
await send("Page.navigate", { url: base }); await sleep(3500);
await shot("02-tableau-de-bord");
const nid = await ev(`fetch("/api/overview?days=7").then(r=>r.json()).then(d=>d.narratives.find(n=>n.sources>1)?.id ?? d.narratives[0].id)`);
await ev(`loadDetail(${nid})`); await sleep(1800); await shot("03-recit-detail");
await ev(`closeDetail()`); await sleep(400);
await ev(`loadRegion("Centre")`); await sleep(1800); await shot("04-region");
await ev(`closeDetail()`); await sleep(400);
await size(1600, 1900); await nav("live"); await sleep(2500); await shot("05-flux-en-direct");
const url = await ev(`fetch("/api/feed?hours=168&images=true&limit=5").then(r=>r.json()).then(d=>d.items[0]?.url)`);
await size(1600, 1000); await ev(`loadItem(${JSON.stringify(url)}, null)`); await sleep(2000); await ev(`document.querySelector("#detail").scrollTop = 700`); await shot("06-publication-atomique");
await ev(`closeDetail()`); await sleep(400);
await size(1600, 1300); await nav("abroad"); await shot("07-regard-etranger");
await size(1600, 1500); await nav("settings"); await shot("08-reglages");
await ev(`document.querySelector("#aipanel").scrollIntoView()`); await size(1600, 1000); await shot("09-reglages-ia");
await size(1600, 1100); for (const [v, n] of [["learn", "10-apprentissage"], ["search", "11-recherche"], ["refs", "12-dementis"], ["reports", "13-rapports"], ["config", "14-sources-alertes"], ["users", "15-comptes"], ["system", "16-systeme"], ["audit", "17-journal"]]) { await nav(v); await shot(n); }
await size(390, 844, true); await nav("dash"); await shot("18-mobile-tableau"); await nav("live"); await shot("19-mobile-flux");
chrome.kill(); process.exit(0);

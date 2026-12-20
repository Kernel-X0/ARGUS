// Real-browser test of the ARGUS interface: drives Chromium through the DevTools protocol
// (real mouse and keyboard events), records JavaScript errors, failed requests and screenshots.
// Usage: node tools/e2e.mjs http://127.0.0.1:8080 admin 'password' [outdir]
import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [base, user, pass, out = "e2e-out"] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const port = 9300 + Math.floor(Math.random() * 500);
const chrome = spawn("chromium", ["--headless=new", "--no-sandbox", "--disable-gpu", `--remote-debugging-port=${port}`, `--user-data-dir=${mkdtempSync(join(tmpdir(), "argus-e2e-"))}`, "--window-size=1600,1000", "about:blank"], { stdio: "ignore" });
const sleep = ms => new Promise(r => setTimeout(r, ms));
let ws, id = 0; const pending = new Map(); const problems = []; const results = [];
async function connect() {
  for (let i = 0; i < 50; i++) {
    try {
      const tabs = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      const tab = tabs.find(t => t.type === "page");
      if (tab) { ws = new WebSocket(tab.webSocketDebuggerUrl); await new Promise((ok, ko) => { ws.onopen = ok; ws.onerror = ko; }); return; }
    } catch {}
    await sleep(200);
  }
  throw new Error("Chromium ne répond pas");
}
const send = (method, params = {}) => new Promise(res => { const i = ++id; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async expr => { const r = await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true }); if (r.result?.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description || "erreur JS"); return r.result?.result?.value; };
const shot = async name => { const r = await send("Page.captureScreenshot", { format: "png" }); writeFileSync(join(out, name + ".png"), Buffer.from(r.result.data, "base64")); };
const waitFor = async (expr, ms = 8000) => { const t0 = Date.now(); while (Date.now() - t0 < ms) { if (await ev(expr).catch(() => false)) return true; await sleep(150); } return false; };
const box = async sel => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return null; e.scrollIntoView({block:"center"}); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2, r.width, r.height]; })()`);
async function click(sel) {
  const b = await box(sel); if (!b || !b[2]) throw new Error("introuvable ou invisible : " + sel);
  for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x: b[0], y: b[1], button: "left", clickCount: 1 });
  await sleep(120);
}
async function type(sel, text) { await click(sel); await ev(`document.querySelector(${JSON.stringify(sel)}).select?.()`); await send("Input.insertText", { text }); }
async function step(name, fn) {
  const before = problems.length;
  try { await fn(); const bad = problems.slice(before); results.push({ name, ok: bad.length === 0, note: bad.join(" | ") }); }
  catch (e) { results.push({ name, ok: false, note: String(e.message || e) }); await shot("ERREUR-" + name.replace(/\W+/g, "-")).catch(() => {}); }
}

await connect();
ws.onmessage = m => {
  const d = JSON.parse(m.data);
  if (d.id && pending.has(d.id)) { pending.get(d.id)({ result: d.result, error: d.error }); pending.delete(d.id); return; }
  if (d.method === "Runtime.exceptionThrown") problems.push("JS : " + (d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text).split("\n")[0]);
  if (d.method === "Runtime.consoleAPICalled" && d.params.type === "error") problems.push("console.error : " + d.params.args.map(a => a.value ?? a.description).join(" ").slice(0, 160));
  if (d.method === "Network.loadingFailed" && !d.params.canceled) problems.push("requête échouée : " + d.params.errorText);
  if (d.method === "Network.responseReceived" && d.params.response.status >= 500) problems.push(`HTTP ${d.params.response.status} ${d.params.response.url}`);
};
for (const m of ["Page.enable", "Runtime.enable", "Network.enable"]) await send(m);
if (process.env.WIDTH) await send("Emulation.setDeviceMetricsOverride", { width: +process.env.WIDTH, height: +(process.env.HEIGHT || 900), deviceScaleFactor: 1, mobile: +process.env.WIDTH < 700 });
let created = null;
const nav = async v => { if (process.env.DEBUG) console.log("nav", v, await ev(`JSON.stringify({sy: scrollY, bar: document.querySelector(".bar").getBoundingClientRect().toJSON(), nav: document.querySelector("#nav").getBoundingClientRect().toJSON(), btn: document.querySelector("#nav [data-v=${v}]").getBoundingClientRect().toJSON()})`)); await ev(`document.querySelector("#nav [data-v=${v}]").scrollIntoView({inline:"center",block:"nearest"})`); await sleep(250); await click(`#nav [data-v="${v}"]`); await waitFor(visible("#v-" + v), 4000); await sleep(350); };
const visible = sel => `(() => { const e = document.querySelector(${JSON.stringify(sel)}); return !!e && e.getBoundingClientRect().width > 0; })()`;

await step("page de connexion", async () => { await send("Page.navigate", { url: base + "/" }); if (!(await waitFor(visible("#loginForm")))) throw new Error("formulaire absent"); await sleep(700); await shot("01-connexion"); });
await step("mauvais mot de passe refusé", async () => { await type("#lu", user); await type("#lp", "mauvais-mot-de-passe"); if (await ev(visible("#lc"))) await type("#lc", "000000"); await click("#loginForm button"); if (!(await waitFor(`document.querySelector("#lerr").textContent.length > 0`))) throw new Error("aucun message d'erreur"); });
await step("connexion", async () => { await ev(`document.querySelector("#lp").value=""`); await type("#lp", pass); await click("#loginForm button"); if (!(await waitFor(visible("#app")))) throw new Error("tableau de bord non affiché"); await sleep(1800); await shot("02-tableau-de-bord"); });
await step("tableau de bord : carte, chiffres, liste", async () => {
  const n = await ev(`document.querySelectorAll("#map .land").length`); const overflow = await ev(`document.documentElement.scrollWidth - document.documentElement.clientWidth`); if (overflow > 2) throw new Error("débordement horizontal de " + overflow + " px : " + await ev(`[...document.querySelectorAll("body *")].filter(e => e.getBoundingClientRect().right > innerWidth + 2 && e.getBoundingClientRect().width > 0).slice(0, 4).map(e => e.tagName + "." + e.className + "#" + e.id).join(", ")`)); if (n !== 10) throw new Error(n + " régions sur la carte au lieu de 10");
  if (!(await ev(`document.querySelectorAll("#kpis .fig, #kpis .v").length > 0`))) throw new Error("pas de chiffres");
});
await step("fenêtre 24 h puis 7 jours", async () => { await click("#w1"); await sleep(700); await shot("03-24h"); await click("#w7"); await sleep(700); });
await step("survol d'une région", async () => { const b = await box("#map .land"); await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: b[0], y: b[1] }); await sleep(300); if (!(await ev(`document.querySelector("#maptip").classList.contains("on")`))) throw new Error("info-bulle absente"); });
await step("ouverture du détail d'un récit", async () => {
  if (!(await ev(visible(".row-story")))) { results.push({ name: "(aucun récit à ouvrir)", ok: true, note: "" }); return; }
  await click(".row-story"); if (!(await waitFor(`document.querySelector("#detail").classList.contains("open")`))) throw new Error("panneau fermé"); await sleep(500); await shot("04-detail");
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await sleep(400);
  if (await ev(`document.querySelector("#detail").classList.contains("open")`)) throw new Error("Échap ne ferme pas le panneau");
});
await step("recherche rapide (touche /)", async () => { if (!(await ev(visible("#quick")))) return; await send("Input.dispatchKeyEvent", { type: "keyDown", key: "/", text: "/", code: "Slash" }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "/", code: "Slash" }); await sleep(200); await type("#quick", "Cameroun"); await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 }); await sleep(900); if (!(await ev(visible("#v-search")))) throw new Error("page recherche non affichée"); await shot("05-recherche"); });

await step("recherche : formulaire et résultats", async () => { await nav("search"); await type("#sq", "Hysacam"); await click("#sform button"); if (!(await waitFor(`document.querySelectorAll("#sres .post").length > 0`))) throw new Error("aucun résultat affiché pour « Hysacam »"); await shot("07-recherche-resultats"); });
await step("recherche rapide : lance la recherche", async () => { if (!(await ev(visible("#quick")))) return; await type("#quick", "Mindef"); await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 }); if (!(await waitFor(`document.querySelectorAll("#sres .post").length > 0 && document.querySelector("#sq").value === "Mindef"`))) throw new Error("la barre rapide n'affiche aucun résultat"); });
await step("sources : ajouter puis supprimer un mot-clé", async () => { await nav("config"); const w = "motcle" + Date.now(); await type("#kwnew", w); await click("#kwform button"); if (!(await waitFor(`document.querySelector("#kws").textContent.includes("${w}")`))) throw new Error("mot-clé absent après ajout"); await ev(`[...document.querySelectorAll("#kws .item")].find(e => e.textContent.includes("${w}")).querySelector("button").click()`); if (!(await waitFor(`!document.querySelector("#kws").textContent.includes("${w}")`))) throw new Error("mot-clé non supprimé"); });
await step("sources : ajouter puis supprimer un flux RSS", async () => { await nav("config"); const w = "flux" + Date.now(); await type("#srcname", w); await type("#srcurl", "https://example.org/" + w + ".xml"); await click("#srcform button"); if (!(await waitFor(`document.querySelector("#srcs").textContent.includes("${w}")`))) throw new Error("flux absent après ajout"); await ev(`[...document.querySelectorAll("#srcs .item")].find(e => e.textContent.includes("${w}")).querySelector("button").click()`); if (!(await waitFor(`!document.querySelector("#srcs").textContent.includes("${w}")`))) throw new Error("flux non supprimé"); });
await step("alertes : ajouter puis supprimer un destinataire", async () => { await nav("config"); const w = "essai" + Date.now() + "@example.org"; await type("#ra", w); await click("#rform button"); if (!(await waitFor(`document.querySelector("#rlist").textContent.includes("example.org")`))) throw new Error("destinataire absent après ajout"); await ev(`[...document.querySelectorAll("#rlist .item")].find(e => e.textContent.includes("example.org")).querySelector("button:last-child").click()`); await sleep(600); });
await step("démentis : recherche et suppression", async () => { await nav("refs"); const t = "Controle " + Date.now(); await type("#rft", t); await type("#rfb", "texte"); await click("#rfform button"); if (!(await waitFor(`document.querySelector("#rflist").textContent.includes("${t}")`))) throw new Error("démenti absent"); await type("#rsq", t); await click("#rsform button"); await sleep(600); if (!(await ev(`document.querySelector("#rflist").textContent.includes("${t}")`))) throw new Error("recherche de démenti sans résultat"); await ev(`[...document.querySelectorAll("#rflist .post, #rflist .item")].find(e => e.textContent.includes("${t}")).querySelector("button").click()`); if (!(await waitFor(`!document.querySelector("#rflist").textContent.includes("${t}")`))) throw new Error("démenti non supprimé"); });
for (const [v, label] of [["refs", "démentis"], ["reports", "rapports"], ["config", "sources"], ["users", "comptes"], ["audit", "journal"]]) {
  await step("page " + label, async () => { await nav(v); if (!(await ev(visible("#v-" + v)))) throw new Error("page non affichée"); await shot("06-" + v); });
}
await step("créer un démenti", async () => { await nav("refs"); const t = "Test navigateur " + Date.now(); await type("#rft", t); await type("#rfb", "Texte de contrôle automatique."); await click("#rfform button"); created = t; if (!(await waitFor(`document.querySelector("#rflist").textContent.includes("Test navigateur")`))) throw new Error("démenti absent de la liste"); if (!(await ev(`document.querySelector("#rflist").textContent.includes("en attente de validation")`))) throw new Error("le démenti devrait attendre une seconde validation"); if (await ev(`!!document.querySelector("#rflist [data-v]")`)) throw new Error("l'auteur ne doit pas pouvoir valider son propre démenti"); await shot("15-dementi-attente"); });
await step("nettoyage du démenti de test", async () => {
  const left = await ev(`(async () => { const r = await api("/api/refutations"); const l = Array.isArray(r) ? r : (r.items || r.refutations || []); for (const x of l) if (x.title.startsWith("Test navigateur")) await api("/api/refutations/" + x.id, { method: "DELETE" }); return (await api("/api/refutations").then(r => Array.isArray(r) ? r : (r.items || r.refutations || []))).filter(x => x.title.startsWith("Test navigateur")).length; })()`);
  if (left) throw new Error(left + " démenti(s) de test restent");
});

await step("machine à remonter le temps : lecture, curseur, retour au direct", async () => {
  await nav("dash"); await sleep(600);
  await click("#tmplay"); if (!(await waitFor(`document.querySelector("#tmmode").textContent === "REJEU"`))) throw new Error("le mode rejeu ne s'active pas");
  const t1 = await ev(`document.querySelector("#tmtime").textContent`); await sleep(1500); const t2 = await ev(`document.querySelector("#tmtime").textContent`);
  if (t1 === t2) throw new Error("la lecture n'avance pas (" + t1 + ")"); await shot("08-rejeu");
  await click("#tmplay");
  await ev(`(() => { const e = document.querySelector("#tmslider"); e.value = 60; e.dispatchEvent(new Event("input", { bubbles: true })); })()`); await sleep(500);
  const t3 = await ev(`document.querySelector("#tmtime").textContent`); if (t3 === t2) throw new Error("le curseur ne change pas l'heure");
  await click("#tmlive"); if (!(await waitFor(`document.querySelector("#tmmode").textContent === "EN DIRECT"`))) throw new Error("retour au direct impossible");
  await sleep(700); if (!(await ev(`document.querySelectorAll("#list .row-story").length > 0`))) throw new Error("le fil est vide après retour au direct");
});
await step("palette matrix puis retour cyan", async () => {
  await nav("dash"); await click("#hud"); await sleep(400);
  const acc = await ev(`getComputedStyle(document.documentElement).getPropertyValue("--acc").trim()`); if (acc !== "#4ade80") throw new Error("accent matrix absent : " + acc); await shot("09-matrix");
  await click("#hud"); await sleep(300); const back = await ev(`getComputedStyle(document.documentElement).getPropertyValue("--acc").trim()`); if (back === "#4ade80") throw new Error("retour au cyan impossible");
});
await step("fond de carte clair puis sombre", async () => { await nav("dash"); await click('#layers [data-l="light"]'); await sleep(300); if (await ev(`document.documentElement.dataset.map`) !== "light") throw new Error("fond clair non appliqué"); await shot("10-fond-clair"); await click('#layers [data-l="light"]'); await sleep(200); });

await step("flux en direct : publications, médias, filtre, fiche atomique", async () => {
  await nav("live"); if (!(await waitFor(`document.querySelectorAll("#lfeed .irow").length > 5`))) throw new Error("le flux n'affiche pas de publications");
  if (!(await waitFor(`document.querySelectorAll("#lmedia .mrow").length > 3`))) throw new Error("aucun média listé");
  const hour = await ev(`document.querySelector("#lfeed .it-time b").textContent`); if (!/^\d\d:\d\d$/.test(hour)) throw new Error("heure illisible : " + hour);
  await shot("11-flux");
  await click("#lfeed .item-open"); if (!(await waitFor(`document.querySelector("#detail").classList.contains("open") && document.querySelectorAll("#detail .kv").length >= 12`))) throw new Error("fiche de publication incomplète");
  const txt = await ev(`document.querySelector("#detail").textContent`); for (const w of ["Publiée le", "Détectée par ARGUS", "Délai de détection", "Lien complet", "Le média"]) if (!txt.includes(w)) throw new Error("rubrique absente : " + w);
  await sleep(400); await shot("12-fiche-publication");
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await sleep(300);
  const before = await ev(`document.querySelectorAll("#lfeed .irow").length`); await click("#lmedia .mrow"); await sleep(900);
  const after = await ev(`document.querySelectorAll("#lfeed .irow").length`); if (!(after > 0 && after <= before)) throw new Error("le filtre par média ne change pas la liste");
});
await step("carte : un clic sur une région ouvre son panneau", async () => {
  await nav("dash"); await sleep(700); await click("#map .land"); if (!(await waitFor(`document.querySelector("#detail").classList.contains("open") && document.querySelector("#detail h3")`))) throw new Error("aucun panneau de région");
  const txt = await ev(`document.querySelector("#detail").textContent`); if (!txt.includes("Région") && !txt.includes("Region")) throw new Error("ce n'est pas un panneau de région"); await sleep(400); await shot("13-region");
  if (await ev(`document.querySelectorAll("#detail .irow").length`) > 0) { await click("#detail .irow .item-open"); if (!(await waitFor(`document.querySelector("#dback")`))) throw new Error("pas de bouton retour depuis la fiche"); await click("#dback"); if (!(await waitFor(`document.querySelector("#detail h3 .dot")`))) throw new Error("le retour ne revient pas à la région"); }
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
});

await step("apprentissage : progression du modèle et récits à qualifier", async () => {
  await nav("learn"); if (!(await waitFor(`document.querySelector("#lrstate") && document.querySelector("#lrstate").textContent.length > 3`))) throw new Error("état du modèle absent");
  const t = await ev(`document.querySelector("#v-learn").textContent`); for (const w of ["Récits qualifiés", "À qualifier en priorité"]) if (!t.includes(w)) throw new Error("rubrique absente : " + w);
  await shot("14-apprentissage");
});
await step("flux : facettes cliquables et compteurs recalculés", async () => {
  await nav("live"); if (!(await waitFor(`document.querySelectorAll("#facets .fc").length > 3`))) throw new Error("pas de facettes");
  const before = await ev(`document.querySelector("#facets .factive b").textContent`);
  await click('#facets [data-f="theme"]'); await sleep(900);
  const after = await ev(`document.querySelector("#facets .factive b").textContent`);
  if (+after >= +before && before !== "0") throw new Error(`le filtre n'a rien réduit (${before} → ${after})`);
  if (!(await ev(`!!document.querySelector("#facets [data-clear]")`))) throw new Error("filtre actif non affiché");
  await shot("20-facettes"); await click("#fclear"); await sleep(700);
});
await step("regard de l'étranger", async () => { await nav("abroad"); if (!(await waitFor(`document.querySelector("#abtot")?.textContent.length > 0`))) throw new Error("page vide"); await shot("21-etranger"); });
await step("réglages : saisie, secret jamais réaffiché, ajout d'un modèle d'IA", async () => {
  await nav("settings"); if (!(await waitFor(`document.querySelectorAll("#setgroups .setgrp").length >= 3`))) throw new Error("groupes absents");
  await ev(`(() => { const i = document.querySelector('[data-k="SMTP_PASSWORD"]'); i.value = "secret-e2e-xyz"; document.querySelector('[data-g="email"] .stsave').click(); })()`);
  await sleep(1200);
  if (!(await waitFor(`document.querySelector('[data-k="SMTP_PASSWORD"]').placeholder.includes("renseigné")`))) throw new Error("le secret n'est pas marqué comme enregistré");
  if (await ev(`document.documentElement.innerHTML.includes("secret-e2e-xyz")`)) throw new Error("secret réaffiché");
  await ev(`document.querySelector('[data-k="SMTP_PASSWORD"]').value = ""; (async () => { await fetch("/api/settings", {method:"PUT", headers:{"content-type":"application/json"}, body: JSON.stringify({values:{SMTP_PASSWORD:"__clear__"}})}); })()`);
  await ev(`document.querySelector("#aipreset").value = "ollama"`); await click("#aiadd"); await sleep(300);
  if (!(await ev(`!!document.querySelector("#ailist .aip")`))) throw new Error("modèle non ajouté");
  await shot("22-reglages");
});
await step("système : indicateurs, journal intact, sauvegarde chiffrée", async () => {
  await nav("system"); if (!(await waitFor(`document.querySelectorAll("#sysgrid .syc").length >= 10`))) throw new Error("indicateurs absents");
  if (!(await waitFor(`document.querySelector("#sysgrid").textContent.includes("chaîne intacte")`))) throw new Error("chaîne du journal non confirmée");
  await click("#bkmake"); if (!(await waitFor(`document.querySelectorAll("#bklist .frow").length >= 1`))) throw new Error("sauvegarde absente"); await shot("23-systeme");
});
await step("téléchargement du rapport PDF", async () => { const r = await ev(`fetch("/api/report.pdf?days=7").then(async r => [r.status, r.headers.get("content-type"), (await r.arrayBuffer()).byteLength])`); if (r[0] !== 200 || r[1] !== "application/pdf" || r[2] < 1500) throw new Error(JSON.stringify(r)); });
await step("changement de langue", async () => { await nav("dash"); await click("#lang"); await sleep(400); const t = await ev(`document.querySelector("#nav [data-v=dash]").textContent`); await click("#lang"); await sleep(300); if (!/dashboard/i.test(t)) throw new Error("libellé : " + t); });
await step("déconnexion", async () => { await click("#logout"); if (!(await waitFor(visible("#loginForm")))) throw new Error("retour à la connexion impossible"); });

console.log("\nRésultats du test navigateur :");
for (const r of results) console.log(`  ${r.ok ? "✓" : "✗"} ${r.name}${r.note ? "  → " + r.note : ""}`);
const failed = results.filter(r => !r.ok).length;
console.log(`\n${results.length - failed}/${results.length} étapes réussies ; captures dans ${out}/`);
ws.close(); chrome.kill(); process.exit(failed ? 1 : 0);

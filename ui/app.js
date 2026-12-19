"use strict";
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const esc = s => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const safeUrl = u => /^https?:\/\//i.test(u) ? esc(u) : "#";

const I18N = {
  fr: { tagline: "VEILLE DES RÉCITS PUBLICS", user: "IDENTIFIANT", pass: "MOT DE PASSE", code: "CODE À 6 CHIFFRES", enter: "ACCÉDER", sub: "VEILLE // RÉCITS PUBLICS",
    n_dash: "TABLEAU DE BORD", n_search: "RECHERCHE", n_config: "SOURCES", n_audit: "JOURNAL", n_refs: "DÉMENTIS", n_reports: "RAPPORTS", newref: "NOUVEAU DÉMENTI", rep7: "RAPPORT 7 JOURS (PDF)", rep30: "RAPPORT 30 JOURS (PDF)", repnote: "Un rapport est aussi produit automatiquement chaque semaine et conservé ci-dessous.", sugg: "Démentis proches", mkref: "CRÉER UN DÉMENTI", norep: "Aucun rapport automatique pour l'instant.", alerttitle: "ALERTES E-MAIL / SMS", anote: "Une alerte part quand un récit non encore qualifié franchit le seuil du destinataire, puis seulement s'il s'aggrave ou après 12 h de silence. Message sans donnée personnelle : titre et compteurs.", test: "TESTER", sent: "alertes récentes", n_users: "COMPTES", newuser: "NOUVEAU COMPTE", create: "CRÉER", unote: "Le mot de passe est généré et affiché une seule fois, avec le QR code de la double authentification.", scan: "Scannez avec FreeOTP, Aegis ou Google Authenticator", pwonce: "Mot de passe (affiché une seule fois)", reset: "NOUVEAU QR", off: "DÉSACTIVER", on: "RÉACTIVER", out: "SORTIR", stories: "RÉCITS DU JOUR", pick: "Sélectionnez un récit.",
    allplat: "Toutes plateformes", allreg: "Toutes régions", go: "LANCER", kwtitle: "MOTS-CLÉS SUIVIS", srctitle: "FLUX RSS SUPPLÉMENTAIRES", add: "AJOUTER",
    srcnote: "Sources officielles uniquement : API et flux publics. Google Actualités et GDELT sont interrogés pour chaque mot-clé.", collect: "COLLECTER MAINTENANT",
    kw: "mot-clé", k_posts: "PUBLICATIONS 24 H", k_nar: "RÉCITS ACTIFS", k_alert: "PROPAGATION RAPIDE", k_high: "RISQUE ÉLEVÉ", k_src: "SOURCES", last: "dernière collecte",
    risk: { "élevé": "ÉLEVÉ", moyen: "MOYEN", faible: "FAIBLE" }, prop: "PROPAGATION", pub24: "publications/24 h", lasth: "dernière heure", srcs: "sources", base: "moy. 6 h préc.",
    status: { vrai: "VRAI", faux: "FAUX", trompeur: "TROMPEUR", a_verifier: "À VÉRIFIER" }, unq: "NON QUALIFIÉ", qualify: "QUALIFICATION", note: "Note de l'analyste", link: "Lien du communiqué officiel (démenti)",
    save: "ENREGISTRER", clear: "EFFACER", saved: "Enregistré", regions: "Régions citées", posts: "Publications", hourly: "Publications par heure (48 h)", noresults: "Aucun résultat", nonew: "Aucune donnée : lancez une collecte (onglet Sources).",
    nokey: "clé absente", collecting: "Collecte en cours…", ago: "il y a", min: "min", h: "h", d: "j", by: "par", refutation: "Communiqué officiel" },
  en: { tagline: "PUBLIC NARRATIVE MONITORING", user: "USER ID", pass: "PASSWORD", code: "6-DIGIT CODE", enter: "ENTER", sub: "WATCH // PUBLIC NARRATIVES",
    n_dash: "DASHBOARD", n_search: "SEARCH", n_config: "SOURCES", n_audit: "AUDIT LOG", n_refs: "REFUTATIONS", n_reports: "REPORTS", newref: "NEW REFUTATION", rep7: "7-DAY REPORT (PDF)", rep30: "30-DAY REPORT (PDF)", repnote: "A report is also produced automatically every week and kept below.", sugg: "Similar refutations", mkref: "CREATE A REFUTATION", norep: "No automatic report yet.", alerttitle: "E-MAIL / SMS ALERTS", anote: "An alert goes out when an unqualified narrative crosses the recipient's threshold, then only if it worsens or after 12 h of silence. No personal data: title and counters.", test: "TEST", sent: "recent alerts", n_users: "ACCOUNTS", newuser: "NEW ACCOUNT", create: "CREATE", unote: "The password is generated and shown once, with the two-factor QR code.", scan: "Scan with FreeOTP, Aegis or Google Authenticator", pwonce: "Password (shown once)", reset: "NEW QR", off: "DISABLE", on: "ENABLE", out: "LOG OUT", stories: "TODAY'S NARRATIVES", pick: "Select a narrative.",
    allplat: "All platforms", allreg: "All regions", go: "RUN", kwtitle: "TRACKED KEYWORDS", srctitle: "EXTRA RSS FEEDS", add: "ADD",
    srcnote: "Official sources only: APIs and public feeds. Google News and GDELT are queried for every keyword.", collect: "COLLECT NOW",
    kw: "keyword", k_posts: "POSTS 24 H", k_nar: "ACTIVE NARRATIVES", k_alert: "FAST SPREAD", k_high: "HIGH RISK", k_src: "SOURCES", last: "last collection",
    risk: { "élevé": "HIGH", moyen: "MEDIUM", faible: "LOW" }, prop: "SPREADING", pub24: "posts/24 h", lasth: "last hour", srcs: "sources", base: "avg. prev. 6 h",
    status: { vrai: "TRUE", faux: "FALSE", trompeur: "MISLEADING", a_verifier: "TO CHECK" }, unq: "UNQUALIFIED", qualify: "QUALIFICATION", note: "Analyst note", link: "Official statement link (rebuttal)",
    save: "SAVE", clear: "CLEAR", saved: "Saved", regions: "Regions mentioned", posts: "Posts", hourly: "Posts per hour (48 h)", noresults: "No result", nonew: "No data: run a collection (Sources tab).",
    nokey: "no key", collecting: "Collecting…", ago: "", min: "min ago", h: "h ago", d: "d ago", by: "by", refutation: "Official statement" },
};
let lang = localStorage.getItem("argus_lang") || "fr";
const T = () => I18N[lang];
const REGIONS = ["Adamaoua", "Centre", "Est", "Extrême-Nord", "Littoral", "Nord", "Nord-Ouest", "Ouest", "Sud", "Sud-Ouest"];
let me = null, selected = null, timer = null;

function applyLang() {
  document.documentElement.lang = lang;
  $$("[data-i]").forEach(e => { const v = T()[e.dataset.i]; if (typeof v === "string") e.textContent = v; });
  $$("[data-ph]").forEach(e => e.placeholder = T()[e.dataset.ph]);
  $("#lang").textContent = lang === "fr" ? "EN" : "FR";
}
fetch("/api/mode").then(r => r.json()).then(m => { if (!m.two_factor) { const l = $("#lc").closest("label"); l.style.display = "none"; $("#lc").required = false; } }).catch(() => {});
async function api(path, opt = {}) {
  const r = await fetch(path, { credentials: "same-origin", headers: opt.body ? { "Content-Type": "application/json" } : {}, ...opt });
  const j = await r.json().catch(() => ({}));
  if (r.status === 401 && path !== "/api/login") { showLogin(); throw new Error("auth"); }
  if (!r.ok) throw new Error(j.error || r.statusText);
  return j;
}
function ago(ts) {
  const m = Math.max(0, Math.round((Date.now() / 1000 - ts) / 60)), t = T();
  if (m < 60) return lang === "fr" ? `${t.ago} ${m} ${t.min}` : `${m} ${t.min}`;
  if (m < 1440) return lang === "fr" ? `${t.ago} ${Math.round(m / 60)} ${t.h}` : `${Math.round(m / 60)} ${t.h}`;
  return lang === "fr" ? `${t.ago} ${Math.round(m / 1440)} ${t.d}` : `${Math.round(m / 1440)} ${t.d}`;
}
function spark(a, w = 120, h = 26) {
  const max = Math.max(1, ...a), step = w / (a.length - 1);
  const pts = a.map((v, i) => [i * step, h - 2 - (v / max) * (h - 5)]);
  const d = pts.map((p, i) => (i ? "L" : "M") + p[0].toFixed(1) + " " + p[1].toFixed(1)).join(" ");
  return `<svg class="spark" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none"><path class="fill" d="${d} L${w} ${h} L0 ${h}Z"/><path d="${d}"/></svg>`;
}
function showLogin() { clearInterval(timer); $("#app").classList.add("hidden"); $("#login").classList.remove("hidden"); me = null; }
function showApp() {
  $("#login").classList.add("hidden"); $("#app").classList.remove("hidden");
  $("#whoami").textContent = `${me.user} · ${me.role.toUpperCase()}`;
  $$("[data-role]").forEach(b => b.classList.toggle("hidden", !b.dataset.role.split(",").includes(me.role)));
  $$(".admin-only").forEach(b => b.classList.toggle("hidden", me.role !== "admin"));
  $$(".analyst-only").forEach(b => b.classList.toggle("hidden", me.role === "lecteur"));
  go("dash"); clearInterval(timer); timer = setInterval(() => { if (!$("#v-dash").classList.contains("hidden")) loadDash(true); }, 60000);
}
function go(v) {
  $$("#nav button").forEach(b => b.classList.toggle("on", b.dataset.v === v));
  $$(".view").forEach(s => s.classList.toggle("hidden", s.id !== "v-" + v));
  if (v === "dash") loadDash(); if (v === "config") { loadConfig(); if (me.role === "admin") loadAlerts(); } if (v === "audit") loadAudit(); if (v === "refs") loadRefs(); if (v === "reports") loadReports(); if (v === "users") loadUsers(); if (v === "search") { fillRegions(); }
}
function fillRegions() { const s = $("#sreg"); if (s.options.length < 2) REGIONS.forEach(r => s.add(new Option(r, r))); }

async function loadDash(quiet) {
  const d = await api("/api/overview"), t = T(), k = d.kpi;
  const kp = (key, v, cls = "") => `<div class="kpi ${cls}"><div class="k">${t[key]}</div><div class="v">${v}</div></div>`;
  $("#kpis").innerHTML = kp("k_posts", k.posts24) + kp("k_nar", k.narratives) + kp("k_alert", k.alerts, k.alerts ? "alert" : "") + kp("k_high", k.high, k.high ? "alert" : "") + kp("k_src", k.sources);
  $("#refreshed").textContent = k.last_collect ? `${t.last} : ${ago(k.last_collect)}` : "";
  const L = $("#list");
  if (!d.narratives.length) { L.innerHTML = `<div class="empty">${t.nonew}</div>`; return; }
  L.innerHTML = d.narratives.map(n => `
    <div class="card r-${esc(n.risk)} ${selected === n.id ? "sel" : ""}" data-id="${n.id}">
      <div class="t">${esc(n.label)}</div>
      <div class="s">${n.propagating ? `<span class="badge b-prop">${t.prop}</span>` : ""}<span class="badge b-${esc(n.risk)}">${t.risk[n.risk]}</span>${spark(n.spark)}</div>
      <div class="m">${n.volume24} ${t.pub24} · ${n.last_hour} ${t.lasth} (${t.base} : ${n.baseline}) · ${n.sources} ${t.srcs}
        ${n.status ? ` · <span class="st st-${esc(n.status)}">${t.status[n.status] || ""}</span>` : ""}</div>
    </div>`).join("");
  $$(".card", L).forEach(c => c.onclick = () => { selected = +c.dataset.id; $$(".card", L).forEach(x => x.classList.toggle("sel", x === c)); loadDetail(selected); });
  if (selected && !quiet) loadDetail(selected);
}
async function loadDetail(id) {
  const d = await api("/api/narrative/" + id), n = d.narrative, t = T(), max = Math.max(1, ...d.hourly);
  const canQ = me.role !== "lecteur";
  $("#detail").innerHTML = `
    <h3>${esc(n.label)}</h3>
    <div class="row">${n.status ? `<span class="chip st-${esc(n.status)}">${t.status[n.status] || ""}</span>` : `<span class="chip">${t.unq}</span>`}
      ${n.qualified_by ? `<span class="chip">${t.by} ${esc(n.qualified_by)}</span>` : ""}
      ${n.refutation_url ? `<a class="chip" href="${safeUrl(n.refutation_url)}" target="_blank" rel="noopener noreferrer">${t.refutation} ↗</a>` : ""}</div>
    ${n.note ? `<div class="note">${esc(n.note)}</div>` : ""}
    ${d.suggestions && d.suggestions.length ? `<div class="ptitle"><span>${t.sugg}</span></div>` + d.suggestions.map(r => `<div class="post"><b>${esc(r.title)}</b> <small>${Math.round(r.similarity * 100)} %</small>
      ${r.url ? `<a href="${safeUrl(r.url)}" target="_blank" rel="noopener noreferrer">↗</a>` : ""}${r.body ? `<small>${esc(r.body.slice(0, 220))}</small>` : ""}</div>`).join("") : ""}
    <div class="ptitle"><span>${t.hourly}</span></div>
    <div class="bars">${d.hourly.map(v => `<i style="height:${Math.max(4, v / max * 100)}%" title="${v}"></i>`).join("")}</div>
    ${d.regions.length ? `<div class="ptitle"><span>${t.regions}</span></div><div class="row">${d.regions.map(r => `<span class="chip">${esc(r.region)} · ${r.n}</span>`).join("")}</div>` : ""}
    ${canQ ? `<div class="qual"><div class="ptitle"><span>${t.qualify}</span></div>
      <div class="opts">${["vrai", "faux", "trompeur", "a_verifier"].map(s => `<button class="mini ${n.status === s ? "on" : ""}" data-s="${s}">${t.status[s]}</button>`).join("")}</div>
      <input id="qnote" placeholder="${t.note}" value="${esc(n.note || "")}" maxlength="2000">
      <input id="qlink" placeholder="${t.link}" value="${esc(n.refutation_url || "")}">
      <div class="row"><button class="btn" id="qsave">${t.save}</button><button class="mini" id="qclear">${t.clear}</button><span id="qmsg" class="note"></span></div></div>` : ""}
    <div class="ptitle"><span>${t.posts} (${d.posts.length})</span></div>
    ${d.posts.map(p => `<div class="post"><a href="${safeUrl(p.url)}" target="_blank" rel="noopener noreferrer">${esc(p.title)}</a>
      <small>${esc(p.source)} · ${esc(p.platform)}${p.region ? " · " + esc(p.region) : ""} · ${ago(p.published)}</small></div>`).join("")}`;
  if (canQ) {
    let status = n.status;
    $$(".opts button").forEach(b => b.onclick = () => { status = b.dataset.s; $$(".opts button").forEach(x => x.classList.toggle("on", x === b)); });
    const save = async s => { try { await api(`/api/narrative/${id}/qualify`, { method: "POST", body: JSON.stringify({ status: s, note: $("#qnote").value, refutation_url: $("#qlink").value }) }); $("#qmsg").textContent = t.saved; loadDash(true); loadDetail(id); } catch (e) { $("#qmsg").textContent = e.message; } };
    $("#qsave").onclick = () => save(status); $("#qclear").onclick = () => save("");
  }
}
async function runSearch(e) {
  e && e.preventDefault();
  const p = new URLSearchParams({ q: $("#sq").value, from: $("#sfrom").value, to: $("#sto").value, platform: $("#splat").value, region: $("#sreg").value });
  const d = await api("/api/search?" + p), t = T();
  $("#sres").innerHTML = d.results.length ? d.results.map(r => `<div class="post"><a href="${safeUrl(r.url)}" target="_blank" rel="noopener noreferrer">${esc(r.title)}</a>
    <small>${esc(r.source)} · ${esc(r.platform)}${r.region ? " · " + esc(r.region) : ""} · ${new Date(r.published * 1000).toLocaleString(lang)}</small></div>`).join("") : `<div class="empty">${t.noresults}</div>`;
}
async function loadConfig() {
  const d = await api("/api/config"), adm = me.role === "admin";
  $("#kws").innerHTML = d.keywords.map(k => `<div class="item"><span>${esc(k.term)}</span>${adm ? `<button data-k="${k.id}">✕</button>` : ""}</div>`).join("");
  $("#srcs").innerHTML = d.sources.length ? d.sources.map(s => `<div class="item"><span>${esc(s.name)}<br><small class="note">${esc(s.url)}</small></span>${adm ? `<button data-s="${s.id}">✕</button>` : ""}</div>`).join("") : `<div class="note">—</div>`;
  $("#conn").textContent = `YouTube : ${d.connectors.youtube ? "●" : "○ " + T().nokey} · Telegram : ${d.connectors.telegram ? "●" : "○ " + T().nokey}`;
  $$("#kws button").forEach(b => b.onclick = async () => { await api("/api/keywords/" + b.dataset.k, { method: "DELETE" }); loadConfig(); });
  $$("#srcs button").forEach(b => b.onclick = async () => { await api("/api/sources/" + b.dataset.s, { method: "DELETE" }); loadConfig(); });
}
function showEnrol(d) {
  const t = T();
  $("#enrol").innerHTML = `<div class="ptitle"><span>${esc(d.name)}</span></div>
    ${d.password ? `<div class="note">${t.pwonce}</div><input readonly value="${esc(d.password)}" onclick="this.select()" style="width:100%">` : ""}
    <div class="note">${t.scan}</div><div class="qr">${d.qr}</div><div class="note">secret : ${esc(d.secret)}</div>`;
}
async function loadUsers() {
  const d = await api("/api/users"), t = T();
  $("#ulist").innerHTML = d.users.map(u => `<div class="item"><span>${esc(u.name)} <small class="note">${esc(u.role)}${u.active ? "" : " · désactivé"}</small></span>
    <span><button class="mini" data-r="${u.id}">${t.reset}</button> <button class="mini" data-a="${u.id}" data-on="${u.active ? 0 : 1}">${u.active ? t.off : t.on}</button></span></div>`).join("");
  $$("#ulist [data-r]").forEach(b => b.onclick = async () => showEnrol(await api(`/api/users/${b.dataset.r}/reset2fa`, { method: "POST" })));
  $$("#ulist [data-a]").forEach(b => b.onclick = async () => { try { await api(`/api/users/${b.dataset.a}/active`, { method: "POST", body: JSON.stringify({ active: b.dataset.on === "1" }) }); loadUsers(); } catch (e) { alert(e.message); } });
}
$("#uform").onsubmit = async e => { e.preventDefault(); try { showEnrol(await api("/api/users", { method: "POST", body: JSON.stringify({ name: $("#un").value, role: $("#ur").value }) })); $("#un").value = ""; loadUsers(); } catch (er) { alert(er.message); } };
async function loadAlerts() {
  const d = await api("/api/alerts"), t = T();
  $("#achan").textContent = `SMTP ${d.smtp ? "●" : "○"} · SMS ${d.sms ? "●" : "○"}`;
  $("#rlist").innerHTML = d.recipients.length ? d.recipients.map(r => `<div class="item"><span>${esc(r.kind.toUpperCase())} · ${esc(r.address)} <small class="note">${esc(r.min_level)}</small></span>
    <span><button class="mini" data-t="${r.id}">${t.test}</button> <button data-d="${r.id}">✕</button></span></div>`).join("") : `<div class="note">—</div>`;
  $("#alog").innerHTML = d.recent.length ? `<div class="ptitle"><span>${t.sent}</span></div>` + d.recent.map(a => `<div class="item"><span>${esc(a.label)}</span><span class="note">${new Date(a.ts * 1000).toLocaleString(lang)}</span></div>`).join("") : "";
  $$("#rlist [data-d]").forEach(b => b.onclick = async () => { await api("/api/recipients/" + b.dataset.d, { method: "DELETE" }); loadAlerts(); });
  $$("#rlist [data-t]").forEach(b => b.onclick = async () => { try { await api(`/api/recipients/${b.dataset.t}/test`, { method: "POST" }); b.textContent = "✓"; } catch (e) { alert(e.message); } });
}
$("#rform").onsubmit = async e => { e.preventDefault(); try { await api("/api/recipients", { method: "POST", body: JSON.stringify({ kind: $("#rk").value, address: $("#ra").value, min_level: $("#rl").value }) }); $("#ra").value = ""; loadAlerts(); } catch (er) { alert(er.message); } };
async function loadRefs(e) {
  e && e.preventDefault();
  const d = await api("/api/refutations?q=" + encodeURIComponent($("#rsq").value)), t = T();
  $("#rflist").innerHTML = d.refutations.length ? d.refutations.map(r => `<div class="post"><b>${esc(r.title)}</b>
    ${r.url ? `<a href="${safeUrl(r.url)}" target="_blank" rel="noopener noreferrer">↗</a>` : ""}${me.role === "admin" ? ` <button data-x="${r.id}">✕</button>` : ""}
    ${r.body ? `<small>${esc(r.body)}</small>` : ""}<small>${t.by} ${esc(r.by)} · ${new Date(r.created * 1000).toLocaleDateString(lang)}</small></div>`).join("") : `<div class="empty">${t.noresults}</div>`;
  $$("#rflist [data-x]").forEach(b => b.onclick = async () => { await api("/api/refutations/" + b.dataset.x, { method: "DELETE" }); loadRefs(); });
}
$("#rsform").onsubmit = loadRefs;
$("#rfform").onsubmit = async e => { e.preventDefault(); try { await api("/api/refutations", { method: "POST", body: JSON.stringify({ title: $("#rft").value, body: $("#rfb").value, url: $("#rfu").value }) }); $("#rfform").reset(); loadRefs(); } catch (er) { alert(er.message); } };
async function loadReports() {
  const d = await api("/api/reports"), t = T();
  $("#replist").innerHTML = d.reports.length ? d.reports.map(n => `<div class="item"><a href="/api/reports/${encodeURIComponent(n)}">${esc(n)}</a></div>`).join("") : `<div class="note">${t.norep}</div>`;
}
async function loadAudit() {
  const d = await api("/api/audit");
  $("#auditlist").innerHTML = d.entries.map(e => `<div class="log"><span>${new Date(e.ts * 1000).toLocaleString(lang)}</span><b>${esc(e.user)}</b><span>${esc(e.action)}</span><span>${esc(e.detail)}</span></div>`).join("");
}

$("#loginForm").onsubmit = async e => {
  e.preventDefault(); $("#lerr").textContent = "";
  try { me = await api("/api/login", { method: "POST", body: JSON.stringify({ user: $("#lu").value, password: $("#lp").value, code: $("#lc").value }) }); $("#lp").value = ""; $("#lc").value = ""; showApp(); }
  catch (er) { $("#lerr").textContent = er.message; }
};
$("#logout").onclick = async () => { await api("/api/logout", { method: "POST" }).catch(() => {}); showLogin(); };
$("#lang").onclick = () => { lang = lang === "fr" ? "en" : "fr"; localStorage.setItem("argus_lang", lang); applyLang(); if (me) go($$("#nav .on")[0].dataset.v); };
$$("#nav button").forEach(b => b.onclick = () => go(b.dataset.v));
$("#sform").onsubmit = runSearch;
$("#kwform").onsubmit = async e => { e.preventDefault(); await api("/api/keywords", { method: "POST", body: JSON.stringify({ term: $("#kwnew").value }) }); $("#kwnew").value = ""; loadConfig(); };
$("#srcform").onsubmit = async e => { e.preventDefault(); try { await api("/api/sources", { method: "POST", body: JSON.stringify({ name: $("#srcname").value, url: $("#srcurl").value }) }); $("#srcname").value = $("#srcurl").value = ""; loadConfig(); } catch (er) { $("#cres").textContent = er.message; } };
$("#collectnow").onclick = async () => { $("#cres").textContent = T().collecting; try { const r = await api("/api/collect", { method: "POST" }); $("#cres").textContent = `${r.fetched} / +${r.added} / ${r.filtered} ✕ / ${r.grouped} ⇢ ${r.errors.length ? " · " + r.errors.join(" | ") : ""}`; } catch (er) { $("#cres").textContent = er.message; } };
setInterval(() => $("#clock").textContent = new Date().toISOString().slice(11, 19) + " UTC", 1000);

applyLang();
api("/api/me").then(u => { me = u; showApp(); }).catch(() => showLogin());

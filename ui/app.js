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
const SENTENCE = ["tagline","user","pass","code","enter","n_dash","n_search","n_config","n_audit","n_refs","n_reports","n_users","newref","rep7","rep30","sugg","mkref","newuser","create","add","go","collect","save","clear","k_posts","k_nar","k_alert","k_high","k_src","alerttitle","kwtitle","srctitle","stories","qualify","reset","off","on","out","test","sent","unq"];
const sc = v => { const l = v.toLowerCase().replace(/pdf/g, "PDF").replace(/sms/g, "SMS").replace(/\brss\b/g, "RSS").replace(/\bqr\b/g, "QR"); return l.charAt(0).toUpperCase() + l.slice(1); };
for (const L of Object.values(I18N)) for (const k of SENTENCE) if (typeof L[k] === "string") L[k] = sc(L[k]);
I18N.fr.n_config = "Sources et alertes"; I18N.en.n_config = "Sources and alerts";
Object.assign(I18N.fr, { v_don: "Répartition", v_hod: "Heure de publication (heure du Cameroun)", v_src: "Médias les plus actifs", v_flow: "Évolution par thème", v_class: "Classification par thème", v_heat: "Thèmes par région", v_gal: "Aperçus en direct", n_system: "Système", bk_t: "Sauvegardes chiffrées", n_abroad: "Regard de l’étranger", ab_t: "Ce que la presse étrangère dit du Cameroun", ab_c: "Pays des médias", ab_th: "Sujets abordés", ab_l: "Dernières publications", l_img: "Avec image", n_settings: "Réglages", st_t: "Tout se règle ici", ai_t: "Intelligence artificielle", n_learn: "Apprentissage", lr_t: "Détection apprise de vos décisions", lr_pos: "Récits qualifiés faux ou trompeurs (+ démentis)", lr_neg: "Récits qualifiés vrais", lr_train: "Réentraîner maintenant", lr_next: "À qualifier en priorité", townt: "Villes les plus citées", l_social: "Réseaux sociaux", l_refresh: "Collecter maintenant", n_live: "Flux en direct", l_1h: "dernière heure", l_24: "24 heures", l_srcn: "médias actifs (24 h)", l_col: "dernière collecte", l_allsrc: "Tous les médias", l_rel: "Pertinents seulement", l_filter: "Filtrer les titres…", l_pubs: "Publications", l_media: "Médias suivis", l_feeds: "État des flux RSS", tm_t: "Machine à remonter le temps", tm_live: "En direct", tm_live_l: "EN DIRECT", tm_replay: "REJEU", tm_note: "Reconstitué à partir des dates de publication (fenêtre glissante de {w} h). Les récits sont ceux d’aujourd’hui.", tm_loading: "Chargement de l’historique…", tm_sliding: "glissantes", tm_new: "Nouvelles", tm_lasth: "dans l’heure", tm_sub: "Rejeu : l’état de la carte à l’heure indiquée. Revenez à « En direct » pour les données actuelles.", tm_empty: "Aucune publication à cette heure.", alertw: "Alerte", lvl: "niv.", l_light: "Fond clair", l_rcol: "Couleur par région", searching: "Recherche en cours…", resw: "résultats", seenar: "voir le récit", nohint: "La recherche ignore les accents et la casse ; tous les mots saisis doivent apparaître dans le titre ou le résumé.", on_: "actif", off_: "non configuré", smtp_help: "Pour envoyer des e-mails, renseignez le serveur d’envoi dans Réglages › E-mail.", sms_help: "Pour les SMS et WhatsApp, renseignez Twilio (ou une passerelle) dans Réglages › SMS et WhatsApp.", conn_help: "Les clés YouTube et Telegram se saisissent dans Réglages › Réseaux sociaux. Sans clé, seuls la presse et les flux RSS sont collectés.", norecip: "Aucun destinataire : ajoutez une adresse ci-dessous.", nosrc: "Aucun flux supplémentaire.", noref: "Aucun démenti enregistré. Créez-en un avec le formulaire : il sera proposé automatiquement sur les récits proches.", unloc: "publications sans lieu identifié", live: "En direct", l_nb: "Pays voisins", l_city: "Villes", l_grid: "Grille", l_sweep: "Balayage", noreg: "Région non précisée", sitt: "Situation", tens: "Indice de tension", regt: "Régions les plus citées", g_emb: "Regroupement par le sens", g_lex: "Regroupement par vocabulaire", origin: "Première apparition", spread: "reprise par", detach: "Détacher", detached: "Publication détachée dans son propre récit", prox: "proximité avec le récit", timeline: "Chronologie", quick: "Rechercher…", within: "en", act: "Activité", sit: "Situation au", postsw: "publications", from: "issues de", span1: "sur les dernières 24 heures", span7: "sur les 7 derniers jours", topreg: "Région la plus citée", calm: "Aucune alerte en cours", nodata: "Aucune publication sur la période", nodata2: "Lancez une collecte depuis « Sources et alertes » pour alimenter le tableau de bord.", fig_posts: "Publications", fig_nar: "Récits suivis", fig_src: "Sources", fig_todo: "À qualifier", act24: "Publications par heure, 24 h", regmap: "Régions citées, 7 jours", few: "peu", many: "beaucoup", stories: "Récits à traiter", pick: "Sélectionnez un récit pour voir son détail.",
  h_posts: "publications collectées", h_nar: "regroupées par sujet", h_alert: "en propagation", h_high: "à risque élevé", h_src: "sur 24 h", peak: "pic", now: "maintenant", vsprev: "vs période précédente" });
Object.assign(I18N.en, { v_don: "Breakdown", v_hod: "Publication hour (Cameroon time)", v_src: "Most active outlets", v_flow: "Trend by theme", v_class: "Classification by theme", v_heat: "Themes by region", v_gal: "Live previews", n_system: "System", bk_t: "Encrypted backups", n_abroad: "Foreign view", ab_t: "What the foreign press says about Cameroon", ab_c: "Outlet countries", ab_th: "Topics covered", ab_l: "Latest publications", l_img: "With image", n_settings: "Settings", st_t: "Everything is set here", ai_t: "Artificial intelligence", n_learn: "Learning", lr_t: "Detection learned from your decisions", lr_pos: "Narratives qualified false or misleading (+ refutations)", lr_neg: "Narratives qualified true", lr_train: "Refit now", lr_next: "Qualify these first", townt: "Most cited towns", l_social: "Social networks", l_refresh: "Collect now", n_live: "Live wire", l_1h: "last hour", l_24: "24 hours", l_srcn: "active outlets (24 h)", l_col: "last collection", l_allsrc: "All outlets", l_rel: "Relevant only", l_filter: "Filter titles…", l_pubs: "Posts", l_media: "Followed outlets", l_feeds: "RSS feed status", tm_t: "Time machine", tm_live: "Live", tm_live_l: "LIVE", tm_replay: "REPLAY", tm_note: "Rebuilt from publication dates ({w} h sliding window). Narratives are today’s grouping.", tm_loading: "Loading history…", tm_sliding: "sliding", tm_new: "New", tm_lasth: "in the hour", tm_sub: "Replay: the map as it stood at the time shown. Go back to “Live” for current data.", tm_empty: "No posts at this hour.", alertw: "Alert", lvl: "lvl", l_light: "Light map", l_rcol: "Colour per region", searching: "Searching…", resw: "results", seenar: "view narrative", nohint: "Search ignores accents and case; every word typed must appear in the title or summary.", on_: "active", off_: "not configured", smtp_help: "To send e-mails, fill in the mail server in Settings › E-mail.", sms_help: "For SMS and WhatsApp, fill in Twilio (or a gateway) in Settings › SMS and WhatsApp.", conn_help: "YouTube and Telegram keys go in Settings › Social networks. Without keys only press and RSS feeds are collected.", norecip: "No recipient: add an address below.", nosrc: "No extra feed.", noref: "No refutation yet. Create one with the form: it will be suggested on similar narratives.", unloc: "posts with no place identified", live: "Live", l_nb: "Neighbours", l_city: "Cities", l_grid: "Grid", l_sweep: "Sweep", noreg: "Region not specified", sitt: "Situation", tens: "Tension index", regt: "Most cited regions", g_emb: "Grouped by meaning", g_lex: "Grouped by vocabulary", origin: "First seen", spread: "picked up by", detach: "Detach", detached: "Post moved to its own narrative", prox: "closeness to the narrative", timeline: "Timeline", quick: "Search…", within: "within", act: "Activity", sit: "Situation on", postsw: "posts", from: "from", span1: "over the last 24 hours", span7: "over the last 7 days", topreg: "Most cited region", calm: "No active alert", nodata: "No posts in this period", nodata2: "Run a collection from “Sources and alerts” to fill the dashboard.", fig_posts: "Posts", fig_nar: "Tracked narratives", fig_src: "Sources", fig_todo: "To qualify", act24: "Posts per hour, 24 h", regmap: "Regions mentioned, 7 days", few: "few", many: "many", stories: "Narratives to review", pick: "Select a narrative to see its details.",
  h_posts: "posts collected", h_nar: "grouped by topic", h_alert: "spreading", h_high: "high risk", h_src: "over 24 h", peak: "peak", now: "now", vsprev: "vs previous period" });
let lang = localStorage.getItem("argus_lang") || "fr";
const T = () => I18N[lang];
const REGIONS = ["Adamaoua", "Centre", "Est", "Extrême-Nord", "Littoral", "Nord", "Nord-Ouest", "Ouest", "Sud", "Sud-Ouest"];
const L = (fr, en) => lang === "fr" ? fr : en;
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
function showLogin() { loginMap(); clearInterval(timer); $("#app").classList.add("hidden"); $("#login").classList.remove("hidden"); me = null; }
function showApp() {
  $("#login").classList.add("hidden"); $("#app").classList.remove("hidden");
  $("#whoname").textContent = me.user; $("#whorole").textContent = me.role;
  $$("[data-role]").forEach(b => b.classList.toggle("hidden", !b.dataset.role.split(",").includes(me.role)));
  $$(".admin-only").forEach(b => b.classList.toggle("hidden", me.role !== "admin"));
  $$(".analyst-only").forEach(b => b.classList.toggle("hidden", me.role === "lecteur"));
  go("dash"); clearInterval(timer); timer = setInterval(() => { if (!$("#v-dash").classList.contains("hidden") && TM.live) loadDash(true); }, 60000);
}
function go(v) {
  $$("#nav button").forEach(b => b.classList.toggle("on", b.dataset.v === v));
  closeDetail(); document.body.classList.toggle("on-dash", v === "dash");
  $$(".view").forEach(s => s.classList.toggle("hidden", s.id !== "v-" + v));
  if (v === "dash") loadDash(); if (v === "config") { loadConfig(); if (me.role === "admin") loadAlerts(); } if (v === "live") loadLive(); if (v === "learn") loadLearn(); if (v === "settings") loadSettings(); if (v === "abroad") loadAbroad(); if (v === "system") loadSystem(); if (v === "audit") loadAudit(); if (v === "refs") loadRefs(); if (v === "reports") loadReports(); if (v === "users") loadUsers(); if (v === "search") { fillRegions(); }
}
function fillRegions() { const s = $("#sreg"); if (s.options.length < 2) REGIONS.forEach(r => s.add(new Option(r, r))); }

function toast(msg, kind = "ok") {
  let box = $("#toasts"); if (!box) { box = document.createElement("div"); box.id = "toasts"; document.body.appendChild(box); }
  const t = document.createElement("div"); t.className = "toast " + kind; t.textContent = msg; box.appendChild(t);
  setTimeout(() => { t.classList.add("out"); setTimeout(() => t.remove(), 300); }, kind === "err" ? 6000 : 3200);
}
let LAST = {};
function countUp(el) {
  const target = +el.textContent; if (!target || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const t0 = performance.now(), dur = 700;
  const step = now => { const f = Math.min(1, (now - t0) / dur), e = 1 - Math.pow(1 - f, 3); el.textContent = Math.round(target * e); if (f < 1) requestAnimationFrame(step); else el.textContent = target; };
  requestAnimationFrame(step);
}
let days = +(localStorage.getItem("argus_days") || 7);
const RAMP = [[0, [29, 74, 143]], [.4, [47, 128, 214]], [.68, [128, 108, 232]], [.86, [232, 110, 150]], [1, [255, 90, 95]]];
function heat(t) {
  for (let i = 1; i < RAMP.length; i++) if (t <= RAMP[i][0]) {
    const [t0, c0] = RAMP[i - 1], [t1, c1] = RAMP[i], f = (t - t0) / (t1 - t0);
    return `rgb(${c0.map((v, j) => Math.round(v + (c1[j] - v) * f)).join(",")})`;
  }
  return "rgb(255,90,95)";
}
// Label nudges (map units) where a small region would collide with a neighbour.
// One hue per region (identity), brightness carries the activity; the heat ramp stays available as a layer option.
const REGCOL = { "Extrême-Nord": "#ffb020", Nord: "#ff7a45", Adamaoua: "#2cf5a0", Est: "#b6f542", Centre: "#45d8ff", Sud: "#12b886", Littoral: "#3b82f6", "Sud-Ouest": "#8a7bff", "Nord-Ouest": "#ff5fa2", Ouest: "#ffd166" };
const NUDGE = { Littoral: [52, -8], Centre: [40, -30], Sud: [50, 46], "Sud-Ouest": [-30, 16], "Nord-Ouest": [-14, -14], Ouest: [30, 22] };
function regFill(name, n, max) {
  if (!layerOn("rcol")) return n ? heat(.12 + .88 * n / Math.max(max, 6)) : "#0b1a31";
  const k = n ? .46 + .5 * Math.min(1, n / Math.max(max, 4)) : .16;
  return `color-mix(in srgb, ${REGCOL[name] || "#45d8ff"} ${Math.round(k * 100)}%, #07111f)`;
}
const CITYREG = { "Yaoundé": "Centre", Douala: "Littoral", Garoua: "Nord", Maroua: "Extrême-Nord", Bamenda: "Nord-Ouest", Bafoussam: "Ouest", "Ngaoundéré": "Adamaoua", Bertoua: "Est", Ebolowa: "Sud", Buea: "Sud-Ouest" };
const CITYOFF = { Douala: [-14, 22, "end"], Buea: [-12, -8, "end"], Bamenda: [-12, 6, "end"], Bafoussam: [-12, -10, "end"], "Yaoundé": [14, 6, "start"] };
function drawMap(list, hot, towns) {
  const m = Object.fromEntries(list.map(r => [r.region, r.n])), max = Math.max(1, ...Object.values(m)), t = T();
  const tn = Object.fromEntries((towns || []).map(x => [x.name, x.n]));
  $("#map").setAttribute("viewBox", "-60 -95 790 1200");
  let g = "";
  for (let x = -500; x <= 1100; x += 100) g += `<path class="grat" d="M${x} -200V1260"/>`;
  for (let y = -200; y <= 1260; y += 100) g += `<path class="grat" d="M-560 ${y}H1140"/>`;
  g += (CMR.neighbors || []).map(n => `<path class="nb" d="${n.d}"/>`).join("")
    + (CMR.nlabels || []).map(n => `<text class="nbl" x="${n.x}" y="${n.y}">${esc(n.n)}</text>`).join("")
    + (CMR.sea ? `<text class="sea" x="${CMR.sea.x}" y="${CMR.sea.y}" text-anchor="middle">${esc(CMR.sea.n)}</text>` : "");
  const land = Object.entries(CMR.regions).map(([name, r], i) => {
    const n = m[name] || 0, alert = hot.has(name);
    return `<path class="land ${alert ? "alert" : ""}" style="--i:${i};fill:${regFill(name, n, max)}" data-r="${esc(name)}" data-n="${n}" d="${r.d}"/>`;
  }).join("") + [...hot].filter(h => CMR.regions[h]).map(h => `<path class="pulse" d="${CMR.regions[h].d}"/>`).join("");
  const cities = CMR.cities.map(c => {
    const [dx, dy, anchor] = CITYOFF[c.n] || [12, 6, "start"], n = tn[c.n] || 0;
    const mark = c.cap ? `<path class="dia" d="M${c.x} ${c.y - 9}L${c.x + 8} ${c.y}L${c.x} ${c.y + 9}L${c.x - 8} ${c.y}Z"/>` : `<circle cx="${c.x}" cy="${c.y}" r="4.5"/>`;
    const ping = n ? `<circle class="ping" data-a="${(((Math.atan2(c.x - 330, -(c.y - 480)) * 180 / Math.PI) + 360) % 360).toFixed(1)}" cx="${c.x}" cy="${c.y}" r="${(7 + Math.min(14, n * 1.2)).toFixed(1)}"/>` : "";
    return `<g class="city ${c.cap ? "cap" : ""}" data-c="${esc(c.n)}">${ping}${mark}<text x="${c.x + dx}" y="${c.y + dy}" text-anchor="${anchor}">${esc(c.n)}${n ? `<tspan class="cn" dx="6">${n}</tspan>` : ""}</text><title>${esc(c.n)}${n ? " · " + n + " " + t.postsw : ""}</title></g>`;
  }).join("");
  const labels = Object.entries(CMR.regions).map(([name, r]) => {
    const n = m[name] || 0, [dx, dy] = NUDGE[name] || [0, 0], x = r.c[0] + dx, y = r.c[1] + dy;
    return `<text class="rn ${n ? "" : "zero"}" x="${x}" y="${y}">${esc(name)}${n ? `<tspan class="rv" dx="9" style="fill:${REGCOL[name] || "#fff"}">${n}</tspan>` : ""}</text>`;
  }).join("");
  const sweep = `<defs><linearGradient id="swg" x1="0" y1="0" x2="1" y2="0"><stop offset="0" style="stop-color:var(--acc)" stop-opacity="0"/><stop offset="1" style="stop-color:var(--acc)" stop-opacity=".34"/></linearGradient></defs><g class="sweep"><animateTransform attributeName="transform" type="rotate" from="0 330 480" to="360 330 480" dur="9s" repeatCount="indefinite"/><path d="M330 480L330 -300A780 780 0 0 1 700 -150Z" fill="url(#swg)"/></g>`;
  if (!$("#mb")) { $("#map").innerHTML = `<g id="mb"></g>` + sweep; setTimeout(() => $("#map").classList.add("still"), 1600); }
  $("#mb").innerHTML = g + land + labels + cities;
  // The beam sweeps every 9 s; a town named in the press lights up at the instant the beam passes over it.
  const now = $("#map").getCurrentTime ? $("#map").getCurrentTime() : 0;
  $$("#map .ping").forEach(e => { const hit = (((+e.dataset.a - 30 + 360) % 360) / 360) * 9; e.style.animationDelay = ((((hit - now) % 9) + 9) % 9).toFixed(2) + "s"; });
  const rankHtml = (rows, key, col) => { const top = rows[0] ? rows[0].n : 1; return rows.map(r => `<div class="rk" data-k="${esc(r[key])}" data-r="${esc(r.region || r[key])}"><span><u style="background:${REGCOL[r.region || r[key]] || "var(--acc)"}"></u>${esc(r[key])}</span><i><b style="width:${Math.max(4, r.n / top * 100)}%;background:${layerOn("rcol") ? REGCOL[r.region || r[key]] || "var(--acc)" : ""}"></b></i><em>${r.n}</em></div>`).join(""); };
  $("#regrank").innerHTML = rankHtml([...list].sort((a, b) => b.n - a.n).slice(0, 6), "region");
  $("#townrank").innerHTML = towns && towns.length ? rankHtml(towns.slice(0, 6), "name") : `<div class="dim small">${L("Aucune ville citée sur la période.", "No town named in the period.")}</div>`;
  $$("#regrank .rk").forEach(e => e.onclick = () => loadRegion(e.dataset.r));
  $$("#townrank .rk").forEach(e => e.onclick = () => cityFocus(e.dataset.k, e.dataset.r));
  $$("#map .city").forEach(e => e.onclick = ev => { ev.stopPropagation(); cityFocus(e.dataset.c); });
  $("#map").onclick = ev => { if (ev.target.id === "map" && $("#cityfx").classList.contains("on")) cityBlur(); };
  const tip = $("#maptip"), wrap = $(".mapwrap");
  $$("#map .land").forEach(p => {
    p.onmousemove = e => { const b = wrap.getBoundingClientRect(); tip.style.left = Math.min(e.clientX - b.left + 14, b.width - 220) + "px"; tip.style.top = (e.clientY - b.top + 14) + "px";
      tip.innerHTML = `<b>${esc(p.dataset.r)}</b> · ${p.dataset.n} ${t.postsw}`; tip.classList.add("on"); };
    p.onmouseleave = () => tip.classList.remove("on");
    p.onclick = () => loadRegion(p.dataset.r);
  });
}
function activity(d) {
  const t = T(), kept = days === 1 ? d.hourly : d.daily, wire = days === 1 ? d.wire.hourly : d.wire.daily, n = kept.length;
  const all = wire.map((v, i) => Math.max(v, kept[i])), W = Math.max(240, $("#activity").clientWidth || 290), H = 150, PL = 30, B = 24, T0 = 12;
  const max = Math.max(4, ...all), bw = (W - PL) / n, y = v => T0 + (H - B - T0) * (1 - v / max);
  const when = i => days === 1 ? new Date(Date.now() - (n - 1 - i) * 36e5) : new Date(Date.now() - (n - 1 - i) * 864e5);
  const lab = i => days === 1 ? (i === 0 ? "−24 h" : i === 12 ? "−12 h" : i === n - 1 ? t.now : "") : when(i).toLocaleDateString(lang, { weekday: "short" }).replace(".", "");
  const full = i => days === 1 ? when(i).toLocaleString(lang, { weekday: "short", hour: "2-digit", minute: "2-digit" }).replace(/:\d\d$/, ":00") : when(i).toLocaleDateString(lang, { weekday: "long", day: "numeric", month: "long" });
  const grid = [0, .5, 1].map(f => { const yy = y(max * f); return `<line class="gridl" x1="${PL}" x2="${W}" y1="${yy}" y2="${yy}"/><text class="axis" x="${PL - 6}" y="${yy + 4}" text-anchor="end">${Math.round(max * f)}</text>`; }).join("");
  const peak = Math.max(...all), pi = all.lastIndexOf(peak);
  const bars = all.map((v, i) => { const x = PL + i * bw + bw * .16, w = bw * .68, k = Math.min(kept[i], v);
    return `<g class="abar"><rect class="b-all" x="${x}" y="${y(v)}" width="${w}" height="${Math.max(v ? 2 : 0, y(0) - y(v))}" rx="2"/><rect class="b-kept" x="${x}" y="${y(k)}" width="${w}" height="${Math.max(k ? 2 : 0, y(0) - y(k))}" rx="2"/>
      <rect class="hit" x="${PL + i * bw}" y="${T0}" width="${bw}" height="${H - B - T0}"/><title>${esc(full(i))} : ${v} ${L("articles lus", "articles read")}, ${k} ${L("retenus par l’analyse", "kept by the analysis")}</title></g>
      <text class="axis" x="${x + w / 2}" y="${H - 8}" text-anchor="middle">${lab(i)}</text>`; }).join("");
  const sa = all.reduce((a, b) => a + b, 0), sk = kept.reduce((a, b) => a + b, 0);
  $("#activity").innerHTML = `<div class="actsum"><span><i class="sw all"></i>${L("Articles lus", "Articles read")} <b>${sa}</b></span><span><i class="sw kept"></i>${L("Retenus par l’analyse", "Kept by the analysis")} <b>${sk}</b></span>${peak ? `<span>${L("Pic", "Peak")} <b>${peak}</b> · ${esc(full(pi))}</span>` : ""}</div>
    <svg viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" role="img" aria-label="${L("Articles lus et retenus", "Articles read and kept")}">${grid}${bars}</svg>
    <p class="actnote">${days === 1 ? L("Un barreau par heure.", "One bar per hour.") : L("Un barreau par jour.", "One bar per day.")} ${L("Survolez un barreau pour le détail. La partie claire est ce qui entre dans l’analyse (mots-clés suivis).", "Hover a bar for details. The bright part is what enters the analysis (tracked keywords).")}</p>`;
}
function headline(d) {
  const t = T(), k = d.kpi, plural = (n, one, many) => n > 1 ? many : one;
  const span = days === 1 ? t.span1 : t.span7;
  let h;
  if (k.alerts) h = lang === "fr" ? `${k.alerts} ${plural(k.alerts, "récit se propage", "récits se propagent")} rapidement` : `${k.alerts} ${plural(k.alerts, "narrative is", "narratives are")} spreading fast`;
  else if (k.high) h = lang === "fr" ? `${k.high} ${plural(k.high, "récit à risque élevé", "récits à risque élevé")}` : `${k.high} high-risk ${plural(k.high, "narrative", "narratives")}`;
  else if (!k.posts24) h = t.nodata;
  else h = t.calm;
  const top = [...d.regions].sort((a, b) => b.n - a.n)[0];
  $("#dateline").textContent = new Date().toLocaleDateString(lang, { day: "2-digit", month: "short", year: "numeric" });
  $("#headline").textContent = h;
  $("#subline").textContent = k.posts24 ? `${k.posts24} ${t.postsw} ${t.from} ${k.sources} ${t.srcs} ${span}.${top ? ` ${t.topreg} : ${top.region}.` : ""}` : t.nodata2;
}
function renderFeed(list) {
  const t = T(), LST = $("#list"), one = w => w.replace(/s$/, "");
  LST.innerHTML = list.map(n => {
    const mx = Math.max(1, ...(n.daily || [0]));
    return `<div class="row-story r-${esc(n.risk)} ${n.propagating ? "crit" : ""}" data-id="${n.id}" tabindex="0">
      <div class="hd"><span class="reg">${esc(n.region || n.origin || t.noreg)}</span>${n.coordination ? `<span class="badge coord" title="${L(`${n.coordination.sources} médias ont publié le même titre en ${n.coordination.span_min} min (similarité ${n.coordination.similarity} %)`, `${n.coordination.sources} outlets ran the same headline within ${n.coordination.span_min} min (similarity ${n.coordination.similarity} %)`)}">${L("reprise coordonnée", "coordinated relay")} ×${n.coordination.sources}</span>` : ""}${n.ml != null ? `<span class="badge ml ${n.ml >= 70 ? "hi" : n.ml >= 40 ? "mid" : "lo"}" title="${L("Probabilité de désinformation estimée par le modèle appris de vos qualifications", "Disinformation probability from the model learned from your decisions")}">IA ${n.ml} %</span>` : ""}${n.propagating ? `<span class="badge b-prop">${t.prop}</span>` : `<span class="badge">${t.risk[n.risk]}</span>`}</div>
      <div class="t">${esc(n.label)}</div>
      <div class="chips"><span class="c n">${n.volume} ${n.volume > 1 ? t.postsw : one(t.postsw)}</span>${n.sources != null && n.sources !== "" ? `<span class="c n">${n.sources} ${n.sources > 1 ? t.srcs : one(t.srcs)}</span>` : ""}${n.last_hour ? `<span class="c">▲ ${n.last_hour} / h</span>` : ""}${n.status ? `<span class="st st-${esc(n.status)} badge">${t.status[n.status] || ""}</span>` : ""}
        <span class="mini-bars">${(n.daily || []).map(v => `<i style="height:${v ? Math.max(3, v / mx * 20) : 1}px;opacity:${v ? 1 : .25}"></i>`).join("")}</span></div></div>`;
  }).join("");
  $$(".row-story", LST).forEach(c => { const open = () => { selected = +c.dataset.id; loadDetail(selected); }; c.onclick = open; c.onkeydown = e => { if (e.key === "Enter") open(); }; });
}
async function loadDash(quiet) {
  if (!quiet && !$("#list").children.length) $("#list").innerHTML = '<div class="skel"></div><div class="skel"></div><div class="skel"></div>';
  const d = await api("/api/overview?days=" + days), t = T(), k = d.kpi;
  $$(".range button").forEach(b => b.classList.toggle("on", +b.dataset.days === days));
  const todo = d.narratives.filter(n => !n.status).length;
  const fig = (v, label, hint, cls = "") => `<div class="fig ${cls}"><div class="v">${v}</div><div class="k">${label}</div><div class="d">${hint}</div></div>`;
  const delta = k.prev24 >= 20 ? `${k.posts24 >= k.prev24 ? "+" : ""}${Math.round((k.posts24 - k.prev24) * 100 / k.prev24)} % ${t.vsprev}` : "";
  $("#kpis").innerHTML = fig(k.posts24, t.fig_posts, delta) + fig(d.narratives.length, t.fig_nar, k.alerts ? `${k.alerts} ${t.h_alert}` : "", k.alerts ? "hot" : "")
    + fig(k.sources, t.fig_src, "") + fig(todo, t.fig_todo, k.high ? `${k.high} ${t.h_high}` : "", todo && k.high ? "warn" : "");
  LAST = Object.fromEntries(d.narratives.map(n => [n.id, n]));
  const hot = new Set(d.narratives.filter(n => n.region && (n.propagating || n.risk === "élevé")).map(n => n.region));
  const emb = d.grouping === "embeddings";
  $("#grouping").className = "tech " + (emb ? "on" : "off"); $("#grouping").textContent = emb ? t.g_emb : t.g_lex;
  // Alerts and high-risk narratives drive the index; the backlog of narratives to qualify only adds a little (it used to saturate the gauge by itself).
  const tension = Math.min(100, Math.round(k.alerts * 30 + k.high * 12 + Math.min(20, todo * 0.25)));
  $("#tension").textContent = tension + " / 100"; requestAnimationFrame(() => { $("#tbar").style.width = tension + "%"; });
  const unl = Math.max(0, d.wire.total - d.wire.placed);
  $("#unloc").innerHTML = d.wire.total && unl ? `<b>${unl}</b> ${L("articles sans lieu cité", "articles with no place named")} (${Math.round(unl * 100 / d.wire.total)} %) · ${L("origine = pays du média", "origin = outlet’s country")}` : "";
  const down = d.feeds_down || [];
  $("#health").innerHTML = down.length ? `<a href="#" id="hl">⚠ ${down.length} ${L(down.length > 1 ? "sources en panne" : "source en panne", down.length > 1 ? "sources down" : "source down")} : ${esc(down.slice(0, 3).map(f => f.label.replace(/^(Google Actualités|GDELT) /, "$1 ")).join(", "))}${down.length > 3 ? "…" : ""}</a>` : "";
  if ($("#hl")) $("#hl").onclick = e => { e.preventDefault(); go("live"); };
  const order = { "élevé": 0, moyen: 1, faible: 2 }, tk = [...d.narratives].sort((a, b) => (b.propagating - a.propagating) || (order[a.risk] - order[b.risk]) || (b.volume - a.volume)).slice(0, 14);
  const items = tk.map(n => `<span class="it r-${esc(n.risk)}" data-id="${n.id}"><b>${n.propagating ? t.prop : t.risk[n.risk]}</b>${esc(n.label)}</span>`).join("");
  $("#ticker").innerHTML = items ? `<div class="tag">${t.live}</div><div class="roll">${items}${items}</div>` : "";
  $$("#ticker .it").forEach(el => el.onclick = () => { selected = +el.dataset.id; loadDetail(selected); });
  headline(d); drawMap(d.regions, hot, d.wire.towns); activity(d);
  applyLayers();
  $$("#kpis .v").forEach(el => countUp(el));
  $("#refreshed").textContent = k.last_collect ? `${t.last} ${ago(k.last_collect)}` : "";
  const LST = $("#list");
  if (!d.narratives.length) { LST.innerHTML = `<div class="empty">${t.nonew}</div>`; return; }
  renderFeed(d.narratives);
  if (TM.live) { placeCallouts(d.narratives); tmLoad(); }
}

/* ---------- time machine: replay of the last 7 days, hour by hour */
const TM = { live: true, d: null, i: 167, playing: false, acc: 0, timer: null, loading: null };
async function tmLoad() {
  if (TM.d || TM.loading) return TM.loading;
  TM.loading = api("/api/timeline?window=24").then(d => { TM.d = d; $("#tmslider").max = d.frames.length - 1; $("#tmslider").value = d.frames.length - 1; TM.i = d.frames.length - 1; tmUi(); }).catch(() => { TM.loading = null; });
  return TM.loading;
}
function tmUi() {
  const t = T(), live = TM.live;
  $("#tmmode").textContent = live ? t.tm_live_l : t.tm_replay; $("#tmmode").className = "tmmode " + (live ? "live" : "replay");
  $("#tmplay").textContent = TM.playing ? "❚❚" : "▶";
  $("#tmnote").textContent = TM.d ? t.tm_note.replace("{w}", TM.d.window) : t.tm_loading;
  $("#tm").classList.toggle("on", !live);
  if (live) $("#tmtime").textContent = TM.d ? new Date().toLocaleString(lang, { weekday: "short", day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" }) : "";
}
function tmFrame(i) {
  if (!TM.d) return;
  const f = TM.d.frames[Math.max(0, Math.min(TM.d.frames.length - 1, i))], t = T();
  TM.i = Math.max(0, Math.min(TM.d.frames.length - 1, i)); $("#tmslider").value = TM.i;
  $("#tmtime").textContent = new Date(f.t * 1000).toLocaleString(lang, { weekday: "short", day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
  const rows = f.top.map(([id, c]) => { const LST = LAST[id] || {}; return { id, label: TM.d.labels[id] || "#" + id, risk: LST.risk || "faible", propagating: !!LST.propagating, volume: c, sources: null, last_hour: 0, daily: [], region: LST.region, status: LST.status }; });
  const hot = new Set(rows.filter(n => n.region && (n.propagating || n.risk === "élevé")).map(n => n.region));
  drawMap(Object.entries(f.regions).map(([region, n]) => ({ region, n })), hot);
  const fig = (v, label, hint, cls = "") => `<div class="fig ${cls}"><div class="v">${v}</div><div class="k">${label}</div><div class="d">${hint}</div></div>`;
  $("#kpis").innerHTML = fig(f.n, t.fig_posts, `${TM.d.window} h ${t.tm_sliding}`) + fig(rows.length, t.fig_nar, "") + fig(f.src, t.fig_src, "") + fig(f.new, t.tm_new, t.tm_lasth);
  const alerts = rows.filter(n => n.propagating).length, high = rows.filter(n => n.risk === "élevé").length, tension = Math.min(100, alerts * 30 + high * 12 + rows.filter(n => !n.status).length * 2);
  $("#tension").textContent = tension + " / 100"; $("#tbar").style.width = tension + "%";
  $("#headline").textContent = `${f.n} ${f.n > 1 ? t.postsw : t.postsw.replace(/s$/, "")} · ${TM.d.window} h`;
  $("#subline").textContent = t.tm_sub;
  $("#dateline").textContent = new Date(f.t * 1000).toLocaleDateString(lang, { day: "2-digit", month: "short" });
  $("#unloc").innerHTML = "";
  $$(".callout,.cline").forEach(c => c.remove());
  renderFeed(rows);
  if (!rows.length) $("#list").innerHTML = `<div class="empty">${t.tm_empty}</div>`;
}
async function tmEnter() { await tmLoad(); if (!TM.d) return; TM.live = false; tmUi(); }
function tmStop() { clearInterval(TM.timer); TM.timer = null; TM.playing = false; tmUi(); }
function tmPlay() {
  if (TM.playing) return tmStop();
  tmEnter().then(() => {
    if (!TM.d) return;
    if (TM.i >= TM.d.frames.length - 1) TM.i = 0;
    TM.playing = true; TM.acc = 0; tmUi(); tmFrame(TM.i);
    TM.timer = setInterval(() => {
      TM.acc += (+$("#tmspeed").value) * 0.1; const step = Math.floor(TM.acc); if (!step) return; TM.acc -= step;
      if (TM.i + step >= TM.d.frames.length - 1) { tmFrame(TM.d.frames.length - 1); tmStop(); return; }
      tmFrame(TM.i + step);
    }, 100);
  });
}
function tmLive() { tmStop(); TM.live = true; tmUi(); loadDash(true); }
$("#tmplay").onclick = tmPlay;
$("#tmlive").onclick = tmLive;
$("#tmslider").oninput = async e => { tmStop(); await tmEnter(); tmFrame(+e.target.value); };
$("#tmslider").onpointerdown = () => tmLoad();

/* ---------- map callouts (alert cards pinned on the map) */
function placeCallouts(list) {
  $$(".callout,.cline").forEach(c => c.remove());
  const svg = $("#map"), stage = $(".stage"), ctm = svg.getScreenCTM(), t = T();
  if (!ctm || !TM.live) return;
  const pick = list.filter(n => n.region && CMR.regions[n.region] && !n.status && (n.propagating || n.risk === "élevé")).slice(0, 3);
  const sb = stage.getBoundingClientRect();
  const lines = document.createElementNS("http://www.w3.org/2000/svg", "svg"); lines.setAttribute("class", "cline"); stage.appendChild(lines);
  let y = 64;
  pick.forEach(n => {
    const [cx, cy] = CMR.regions[n.region].c, pt = svg.createSVGPoint(); pt.x = cx; pt.y = cy; const p = pt.matrixTransform(ctm);
    const lvl = n.propagating ? 5 : 4, el = document.createElement("div");
    el.className = "callout lvl" + lvl; el.dataset.id = n.id;
    el.innerHTML = `<div class="ch"><i></i>${t.alertw} · ${t.lvl} ${lvl}</div><div class="ct">${esc(n.label)}</div>`;
    stage.appendChild(el);
    const h = el.offsetHeight; el.style.left = "14px"; el.style.top = y + "px";
    const col = lvl === 5 ? "var(--red)" : "var(--amber)";
    lines.insertAdjacentHTML("beforeend", `<path d="M${14 + el.offsetWidth} ${y + h / 2}L${p.x - sb.left} ${p.y - sb.top}" style="stroke:${col}"/><circle cx="${p.x - sb.left}" cy="${p.y - sb.top}" r="4" style="fill:${col}"/>`);
    y += h + 12;
    el.onclick = () => { selected = n.id; loadDetail(n.id); };
  });
}
window.addEventListener("resize", () => { if (TM.live && LAST) placeCallouts(Object.values(LAST)); });

/* ---------- palette: cyan (default) or matrix green; light map background */
const HUDS = ["cyan", "matrix"];
function applyHud() { const m = localStorage.getItem("argus_hud") || "cyan"; document.documentElement.dataset.hud = m; $("#hud").textContent = m.toUpperCase(); }
$("#hud").onclick = () => { const m = localStorage.getItem("argus_hud") || "cyan"; localStorage.setItem("argus_hud", HUDS[(HUDS.indexOf(m) + 1) % HUDS.length]); applyHud(); };
applyHud();

/* ---------- helpers for exact times */
const pad2 = n => String(n).padStart(2, "0");
const hm = ts => { const d = new Date(ts * 1000); return pad2(d.getHours()) + ":" + pad2(d.getMinutes()); };
const dmy = ts => new Date(ts * 1000).toLocaleDateString(lang, { day: "2-digit", month: "short" }).replace(".", "");
const fullTime = ts => new Date(ts * 1000).toLocaleString(lang, { weekday: "long", day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit", second: "2-digit" });
const isoTime = ts => new Date(ts * 1000).toISOString().replace(".000Z", "Z");
function dur(sec) { sec = Math.abs(Math.round(sec)); if (sec < 60) return sec + " s"; if (sec < 3600) return Math.round(sec / 60) + " min"; if (sec < 86400) return Math.floor(sec / 3600) + " h " + pad2(Math.round(sec % 3600 / 60)); return Math.floor(sec / 86400) + " j " + Math.floor(sec % 86400 / 3600) + " h"; }
const plat = p => ({ presse: L("presse", "press"), rss: "RSS", youtube: "YouTube", telegram: "Telegram" }[p] || p);

/* ---------- drawer stack: a drawer opened from another can go back to it */
let DRAWBACK = null;
function drawerBase(html, back) {
  DRAWBACK = back || null;
  const d = $("#detail");
  d.innerHTML = `<button class="close" id="dclose" aria-label="Fermer">×</button>${back ? `<button class="mini back" id="dback">← ${L("Retour", "Back")}</button>` : ""}` + html;
  $("#dclose").onclick = closeDetail; if (back) $("#dback").onclick = back;
  d.classList.add("open"); $("#scrim").classList.add("on"); d.scrollTop = 0;
}
const kv = (k, v) => v === "" || v == null ? "" : `<div class="kv"><span>${k}</span><div>${v}</div></div>`;

/* ---------- atomic view of one publication */
async function loadItem(url, back) {
  let d;
  try { d = await api("/api/item?url=" + encodeURIComponent(url)); } catch (e) { if (e.message !== "auth") toast(e.message, "err"); return; }
  const n = d.narrative, o = d.outlet;
  const when = s => s ? `${hm(s)} · ${dmy(s)}` : "—";
  const mini = x => x ? `<a href="#" class="item-open" data-u="${esc(x.url)}">${esc(x.title)}</a> <small>${when(x.published)}</small>` : "";
  drawerBase(`
    <div class="kick">${L("Publication", "Publication")} · ${esc(plat(d.platform))}</div>
    <h3>${esc(d.title)}</h3>
    <div class="row">
      <span class="chip ${d.kept ? "ok" : "off"}">${d.kept ? L("Retenue par l’analyse", "Kept by the analysis") : L("Hors filtre (affichée sur le flux seulement)", "Filtered out (wire only)")}</span>
      <span class="chip">${L("Langue", "Language")} : ${d.lang === "?" ? L("indéterminée", "unknown") : d.lang.toUpperCase()}</span>
      <span class="chip" style="color:${REGCOL[d.region] || "inherit"}">${esc(d.where.label)}</span>
    </div>
    <div class="row"><a class="btn" href="${safeUrl(d.url)}" target="_blank" rel="noopener noreferrer">${L("Ouvrir l’article ↗", "Open the article ↗")}</a><button class="mini" id="copyurl">${L("Copier le lien", "Copy link")}</button></div>

    <div class="sec">${L("Identité", "Identity")}</div>
    ${kv(L("Média / compte", "Outlet / account"), `<b>${esc(d.source)}</b>`)}
    ${kv(L("Plateforme", "Platform"), esc(plat(d.platform)))}
    ${kv(L("Domaine", "Domain"), `${esc(d.domain)}${d.via_google_news ? `<br><small>${L("Lien de redirection Google Actualités : l’article se trouve chez", "Google News redirect: the article is at")} ${esc(d.source)}.</small>` : ""}`)}
    ${kv(L("Lien complet", "Full link"), `<code>${esc(d.url)}</code>`)}
    ${kv(L("Identifiant", "Identifier"), d.post_id ? `post #${d.post_id}` : L("flux uniquement (non analysée)", "wire only (not analysed)"))}

    <div class="sec">${L("Provenance", "Provenance")}</div>
    ${kv(L("Lieux cités", "Places named"), d.all_places.length ? d.all_places.map(p => `<span class="chip" style="color:${REGCOL[p.region] || "inherit"}">${esc(p.name)}${p.is_region ? "" : " → " + esc(p.region)}</span>`).join(" ") : `<small>${L("aucun lieu camerounais dans le titre ni le résumé", "no Cameroonian place in the title or summary")}</small>`)}
    ${kv(L("Média basé à", "Outlet based in"), d.where.country || d.where.city ? `${esc([d.where.city, d.where.country].filter(Boolean).join(", "))} <small>(${d.where.basis === "déclaré" ? L("déclaré", "declared") : L("déduit de l’adresse web", "from the web address")})</small>` : `<small>${L("inconnu", "unknown")}</small>`)}
    ${kv(L("Signature", "Byline"), d.author ? `✍ ${esc(d.author)}` : `<small>${d.accounts_shown ? L("non signée dans le flux", "unsigned in the feed") : L("non conservée (ARGUS_SHOW_ACCOUNTS désactivé)", "not kept (ARGUS_SHOW_ACCOUNTS off)")}</small>`)}

    ${d.scope === "foreign" || d.countries.length || d.themes.length ? `${kv(L("Pays cités", "Countries named"), d.countries.length ? d.countries.map(c => `<span class="chip off">${esc(c)}</span>`).join(" ") : `<small>${L("aucun pays étranger", "no foreign country")}</small>`)}${kv(L("Thèmes", "Themes"), d.themes.map(c => `<span class="chip">${esc(c)}</span>`).join(" ") || "—")}` : ""}
    ${d.has_image ? `<div class="sec">${L("Image", "Picture")}</div><img class="bigimg" alt="" src="/api/img?url=${encodeURIComponent(d.url)}" onerror="this.remove()">
      ${d.same_image.length ? `<div class="aibox">${L("Cette image apparaît aussi dans", "This picture also appears in")} ${d.same_image.length} ${L("autre(s) publication(s) :", "other post(s):")}${d.same_image.map(x => `<br>• <a href="#" class="item-open" data-u="${esc(x.url)}">${esc(x.source)}</a> <small>${dmy(x.published)} ${hm(x.published)}${x.distance ? ` · ${L("quasi identique", "near-identical")}` : ` · ${L("identique", "identical")}`}</small>`).join("")}</div>` : `<small class="dim">${L("Aucune autre publication suivie ne porte cette image.", "No other followed post carries this picture.")}</small>`}
      <div id="aiimg">${d.ai_image ? `<div class="aibox">${esc(d.ai_image.text).replace(/\n/g, "<br>")}<small class="dim"><br>${esc(d.ai_image.provider)}</small></div>` : ""}</div>
      <div class="row"><button class="mini" id="aiimgo">${L("Décrire l’image avec l’IA", "Describe the picture with AI")}</button></div>` : ""}
    <div class="sec">${L("Lecture par IA (résumé, traduction, ton)", "AI reading (summary, translation, tone)")}</div>
    <div id="aiit">${d.ai ? `<div class="aibox">${esc(d.ai.text).replace(/\n/g, "<br>")}<small class="dim"><br>${esc(d.ai.provider)}</small></div>` : ""}</div>
    <div class="row"><button class="mini" id="aiitgo">${d.ai ? L("Relancer", "Redo") : L("Résumer et traduire avec l’IA", "Summarise and translate with AI")}</button></div>
    <div class="sec">${L("Chronologie exacte", "Exact timeline")}</div>
    ${kv(L("Publiée le", "Published"), `${esc(fullTime(d.published))}<br><code>${isoTime(d.published)}</code>`)}
    ${kv(L("Ancienneté", "Age"), dur(d.age_s))}
    ${kv(L("Détectée par ARGUS", "Seen by ARGUS"), `${esc(fullTime(d.fetched))}<br><code>${isoTime(d.fetched)}</code>`)}
    ${kv(L("Délai de détection", "Detection delay"), d.delay_s >= 0 ? dur(d.delay_s) : L("avant publication déclarée (horloge du média)", "before declared publication (outlet clock)"))}

    <div class="sec">${L("Contenu", "Content")}</div>
    ${d.summary ? `<blockquote class="quote">${esc(d.summary)}</blockquote>` : `<div class="note">${L("Le flux ne fournit pas de résumé pour cette publication.", "The feed gives no summary for this item.")}</div>`}
    ${kv(L("Titre", "Title"), `${d.title_words} ${L("mots", "words")}, ${d.title.length} ${L("caractères", "characters")}`)}
    ${kv(L("Résumé", "Summary"), d.summary ? `${d.chars} ${L("caractères", "characters")}` : "")}
    ${kv(L("Catégories du flux", "Feed categories"), d.tags.length ? d.tags.map(t => `<span class="chip">${esc(t)}</span>`).join(" ") : `<small>${L("aucune déclarée", "none declared")}</small>`)}

    <div class="sec">${L("Analyse ARGUS", "ARGUS analysis")}</div>
    ${kv(L("Pertinence", "Relevance"), d.matched_keywords.length ? d.matched_keywords.map(k => `<span class="chip ok">${esc(k)}</span>`).join(" ") + `<br><small>${L("Mots-clés suivis qui correspondent (sur", "Matching tracked keywords (out of")} ${d.tracked_keywords}).</small>` : `<small>${d.kept ? L("Trouvée par la recherche de mots-clés de la plateforme (le texte complet, non visible ici, contenait le mot-clé).", "Found by the platform’s keyword search (the full text, not visible here, held the keyword).") : L("Aucun des", "None of the") + " " + d.tracked_keywords + " " + L("mots-clés suivis n’apparaît dans le titre ou le résumé : elle reste sur le flux mais n’entre pas dans l’analyse.", "tracked keywords appears in the title or summary: it stays on the wire but is not analysed.")}</small>`)}
    ${kv(L("Lieu détecté", "Place detected"), d.region_why ? `« ${esc(d.region_why.term)} » → <b>${esc(d.region_why.region)}</b>` : `<small>${L("aucun lieu reconnu dans le titre ni le résumé : la publication n’apparaît sur aucune région de la carte.", "no known place in the title or summary: it appears on no region of the map.")}</small>`)}
    ${kv(L("Vectorisation", "Embedding"), d.has_embedding ? L("oui (sens du texte, 384 dimensions)", "yes (text meaning, 384 dimensions)") : L("non", "no"))}

    ${n ? `<div class="sec">${L("Récit", "Narrative")}</div>
      ${kv(L("Récit", "Narrative"), `<a href="#" id="tonarr">${esc(n.label)}</a>`)}
      ${kv(L("Statut", "Status"), n.status ? `<span class="st st-${esc(n.status)}">${esc(T().status[n.status] || n.status)}</span>${n.qualified_by ? ` <small>${L("par", "by")} ${esc(n.qualified_by)}</small>` : ""}` : L("non qualifié", "unqualified"))}
      ${kv(L("Position", "Position"), `${n.rank}${lang === "fr" ? (n.rank === 1 ? "ʳᵉ" : "ᵉ") : ""} ${L("publication sur", "post out of")} ${n.total} · ${n.sources} ${n.sources > 1 ? T().srcs : T().srcs.replace(/s$/, "")}`)}
      ${kv(L("Première apparition", "First seen"), n.first ? `${esc(n.first.source)} · ${when(n.first.published)}` : "")}
      ${kv(L("Proximité avec le récit", "Closeness to the narrative"), n.sim_centre != null ? `<span class="sim ${n.sim_centre >= 70 ? "hi" : n.sim_centre >= 55 ? "mid" : "lo"}">${n.sim_centre} %</span>` : "")}
      ${n.others.length ? `<div class="sub2">${L("Autres publications du récit", "Other posts in the narrative")}</div>` + n.others.map(x => `<div class="mate"><div>${mini(x)}<br><small>${esc(x.source)}</small></div>${x.sim != null ? `<span class="sim ${x.sim >= 70 ? "hi" : x.sim >= 55 ? "mid" : "lo"}">${x.sim} %</span>` : ""}</div>`).join("") : ""}` : ""}

    ${d.twins.length ? `<div class="sec">${L("Reprises et titres proches", "Relays and near-identical titles")} (${d.twins.length})</div>` + d.twins.map(x => `<div class="mate"><div>${mini(x)}<br><small>${esc(x.source)}</small></div><span class="sim ${x.sim >= 80 ? "hi" : "mid"}">${x.sim} %</span></div>`).join("") : ""}

    <div class="sec">${L("Le média", "The outlet")}</div>
    ${kv(L("Publications", "Posts"), `${o.n24} ${L("sur 24 h", "in 24 h")} · ${o.n7} ${L("sur 7 jours", "in 7 days")}`)}
    ${kv(L("Fiabilité du média", "Outlet reliability"), o.reliability ? `<b class="relb ${o.reliability.score >= 70 ? "hi" : o.reliability.score >= 40 ? "mid" : "lo"}">${o.reliability.score} %</b> <small>${L(`d’après ${o.reliability.true + o.reliability.false} récits qualifiés par vos analystes (${o.reliability.false} faux ou trompeurs)`, `from ${o.reliability.true + o.reliability.false} narratives qualified by your analysts (${o.reliability.false} false or misleading)`)}</small>` : `<small>${L("pas encore assez de récits qualifiés (3 au moins)", "not enough qualified narratives yet (3 minimum)")}</small>`)}
    ${kv(L("Retenues par l’analyse", "Kept by the analysis"), `${o.kept7} / ${o.n7}${o.n7 ? ` (${Math.round(o.kept7 * 100 / o.n7)} %)` : ""}`)}
    ${kv(L("Dernière publication", "Last post"), o.last ? `${when(o.last)} · ${ago(o.last)}` : "")}
    ${o.feed_ok != null ? kv(L("Flux RSS", "RSS feed"), `${o.feed_ok ? `<span class="chip ok">${L("lu normalement", "read normally")}</span>` : `<span class="chip off">${L("en erreur", "failing")}</span> <small>${esc(o.feed_error || "")}</small>`} <small>${L("relevé à", "read at")} ${hm(o.feed_last)}</small>`) : ""}
    ${me.role === "admin" ? `<div class="row"><button class="mini" id="editoutlet">${L("Localiser ce média…", "Set this outlet’s location…")}</button></div>` : ""}
    ${kv(L("Publication précédente du média", "Previous post by this outlet"), mini(o.prev))}
    ${kv(L("Publication suivante du média", "Next post by this outlet"), mini(o.next))}
    <div class="note">${L("Les noms d’auteurs et les comptes personnels ne sont pas conservés, par conception. Pour YouTube et Telegram, le compte est un pseudonyme irréversible.", "Author names and personal accounts are not kept, by design. For YouTube and Telegram the account is an irreversible pseudonym.")}</div>
  `, back);
  $("#copyurl").onclick = () => { navigator.clipboard && navigator.clipboard.writeText(d.url).then(() => toast(L("Lien copié", "Link copied"))); };
  if ($("#aiimgo")) $("#aiimgo").onclick = async () => { const b = $("#aiimgo"); b.disabled = true; b.textContent = L("Analyse de l’image…", "Reading the picture…"); try { const r = await api("/api/ai/image", { method: "POST", body: JSON.stringify({ url: d.url }) }); $("#aiimg").innerHTML = `<div class="aibox">${esc(r.text).replace(/\n/g, "<br>")}<small class="dim"><br>${esc(r.provider)}</small></div>`; } catch (e) { toast(e.message, "err"); } b.disabled = false; b.textContent = L("Décrire l’image avec l’IA", "Describe the picture with AI"); };
  $("#aiitgo").onclick = async () => { const b = $("#aiitgo"); b.disabled = true; b.textContent = L("Lecture…", "Reading…"); try { const r = await api("/api/ai/item", { method: "POST", body: JSON.stringify({ url: d.url }) }); $("#aiit").innerHTML = `<div class="aibox">${esc(r.text).replace(/\n/g, "<br>")}<small class="dim"><br>${esc(r.provider)}</small></div>`; } catch (e) { toast(e.message, "err"); } b.disabled = false; b.textContent = L("Relancer", "Redo"); };
  if ($("#editoutlet")) $("#editoutlet").onclick = () => editOutlet(d.source, d.where, () => loadItem(url, back));
  if (n) $("#tonarr").onclick = e => { e.preventDefault(); selected = n.id; loadDetail(n.id); };
  $$("#detail .item-open").forEach(a => a.onclick = e => { e.preventDefault(); loadItem(a.dataset.u, () => loadItem(url, back)); });
}

/* ---------- a region: what was published, by whom, when */
const VB0 = [-60, -95, 790, 1200];
let VB = VB0.slice(), vbAnim = 0;
function zoomMap(to, ms = 650) {
  const from = VB.slice(), t0 = performance.now(), id = ++vbAnim, ease = x => 1 - Math.pow(1 - x, 3);
  $("#map").classList.toggle("zoomed", to[2] < VB0[2]);
  (function step(t) {
    if (id !== vbAnim) return;
    const k = ease(Math.min(1, (t - t0) / ms));
    VB = from.map((v, i) => v + (to[i] - v) * k);
    $("#map").setAttribute("viewBox", VB.join(" "));
    if (k < 1) requestAnimationFrame(step);
  })(t0);
}
function cityBlur() { $("#cityfx").classList.remove("on"); $$("#map .city.sel").forEach(e => e.classList.remove("sel")); zoomMap(VB0, 550); }
async function cityFocus(name, region) {
  const c = CMR.cities.find(x => x.n === name), reg = region || CITYREG[name] || "";
  if (!c) { loadRegion(reg, name); return; }
  closeDetail();
  const w = 340, h = w * VB0[3] / VB0[2];
  zoomMap([c.x - w * 0.62, c.y - h / 2, w, h]);
  $$("#map .city").forEach(e => e.classList.toggle("sel", e.dataset.c === name));
  const box = $("#cityfx"), col = REGCOL[reg] || "var(--acc)";
  box.classList.add("on");
  box.innerHTML = `<button class="close" id="cfx-x" aria-label="${L("Dézoomer", "Zoom out")}">×</button><div class="kick" style="color:${col}">${c.cap ? L("Capitale", "Capital") + " · " : ""}${esc(reg || "Cameroun")}</div><h3>${esc(name)}</h3><div class="skel" style="height:64px"></div>`;
  $("#cfx-x").onclick = cityBlur;
  let d;
  try { d = await api("/api/region?name=" + encodeURIComponent(reg) + "&place=" + encodeURIComponent(name) + "&days=7"); } catch (e) { if (e.message !== "auth") toast(e.message, "err"); return; }
  if (!box.classList.contains("on")) return;
  const srcs = {}, th = {}, co = {}; d.posts.forEach(p => { srcs[p.source] = (srcs[p.source] || 0) + 1; (p.themes || []).forEach(t => th[t] = (th[t] || 0) + 1); (p.countries || []).forEach(t => co[t] = (co[t] || 0) + 1); });
  const top = o => Object.entries(o).sort((a, b) => b[1] - a[1]).slice(0, 4), mx = Math.max(1, ...d.daily), kept = d.posts.filter(p => p.kept).length;
  const shots = d.posts.filter(p => p.image).slice(0, 3), list = d.posts.slice(0, 4);
  box.innerHTML = `<button class="close" id="cfx-x" aria-label="${L("Dézoomer", "Zoom out")}">×</button>
    <div class="kick" style="color:${col}">${c.cap ? L("Capitale", "Capital") + " · " : ""}${esc(reg || "Cameroun")} · ${L("7 jours", "7 days")}</div>
    <h3><span class="dot" style="background:${col}"></span>${esc(name)}</h3>
    <div class="stats4"><div><b>${d.posts.length}</b><span>${T().postsw}</span></div><div><b>${Object.keys(srcs).length}</b><span>${T().srcs}</span></div><div><b>${d.narratives.length}</b><span>${L("récits", "narratives")}</span></div><div><b>${kept}</b><span>${L("retenues", "kept")}</span></div></div>
    ${d.posts.length ? `<div class="bars">${d.daily.map(v => `<i style="height:${Math.max(4, v / mx * 100)}%;background:${col}" title="${v}"></i>`).join("")}</div>` : ""}
    ${shots.length ? `<div class="cshots">${shots.map(p => `<img alt="" loading="lazy" title="${esc(p.title)}" src="/api/img?url=${encodeURIComponent(p.url)}" onerror="this.remove()">`).join("")}</div>` : ""}
    ${top(th).length ? `<div class="sec">${L("Thèmes", "Themes")}</div><div class="row">${top(th).map(([k, v]) => `<span class="chip">${esc(k)} · ${v}</span>`).join("")}</div>` : ""}
    ${top(co).length ? `<div class="sec">${L("Pays cités avec cette ville", "Countries named alongside")}</div><div class="row">${top(co).map(([k, v]) => `<span class="chip off">${esc(k)} · ${v}</span>`).join("")}</div>` : ""}
    ${top(srcs).length ? `<div class="sec">${L("Qui en parle", "Who covers it")}</div><div class="row">${top(srcs).map(([k, v]) => `<span class="chip">${esc(k)} · ${v}</span>`).join("")}</div>` : ""}
    <div class="sec">${L("Dernières publications", "Latest posts")}</div>
    ${list.length ? list.map(p => `<div class="cpost"><a href="#" class="cfx-item" data-u="${esc(p.url)}">${esc(p.title)}</a><small>${esc(p.source)} · ${ago(p.published)}</small></div>`).join("") : `<div class="dim small">${L("Aucune publication ne cite cette ville sur la période.", "No post names this town over the period.")}</div>`}
    <div class="row"><button class="mini" id="cfx-full">${L("Dossier complet", "Full file")}</button><button class="mini" id="cfx-live">${L("Flux en direct", "Live feed")}</button></div>`;
  $("#cfx-x").onclick = cityBlur;
  $("#cfx-full").onclick = () => loadRegion(reg, name);
  $("#cfx-live").onclick = () => { cityBlur(); go("live"); $("#lreg").value = ""; $("#lq").value = name; loadLive(); };
  $$("#cityfx .cfx-item").forEach(a => a.onclick = e => { e.preventDefault(); loadItem(a.dataset.u, () => cityFocus(name, region)); });
}
async function loadRegion(name, place) {
  let d;
  try { d = await api("/api/region?name=" + encodeURIComponent(name) + (place ? "&place=" + encodeURIComponent(place) : "") + "&days=" + (days === 1 ? 1 : 7)); } catch (e) { if (e.message !== "auth") toast(e.message, "err"); return; }
  const col = REGCOL[name] || "var(--acc)", srcs = {}; d.posts.forEach(p => srcs[p.source] = (srcs[p.source] || 0) + 1);
  const top = Object.entries(srcs).sort((a, b) => b[1] - a[1]), mx = Math.max(1, ...d.daily), last = d.posts[0];
  const kept = d.posts.filter(p => p.kept).length;
  const back = () => loadRegion(name, place);
  drawerBase(`
    <div class="kick" style="color:${col}">${place ? L("Ville", "Town") + (name ? " · " + esc(name) : "") : L("Région", "Region")} · ${d.days === 1 ? L("24 heures", "24 hours") : L("7 jours", "7 days")}</div>
    <h3><span class="dot" style="background:${col}"></span>${esc(place || name)}</h3>
    <div class="stats4"><div><b>${d.posts.length}</b><span>${T().postsw}</span></div><div><b>${top.length}</b><span>${T().srcs}</span></div><div><b>${d.narratives.length}</b><span>${L("récits", "narratives")}</span></div><div><b>${last ? hm(last.published) : "–"}</b><span>${L("dernière", "latest")}</span></div></div>
    ${d.posts.length ? `<div class="bars">${d.daily.map(v => `<i style="height:${Math.max(4, v / mx * 100)}%;background:${col}" title="${v}"></i>`).join("")}</div>` : ""}
    <div class="note">${L("Une publication compte ici quand son titre ou son résumé cite ce lieu. ", "A post counts here when its title or summary names this place. ")}${d.posts.length ? `${kept} ${L("sur", "of")} ${d.posts.length} ${L("sont retenues par l’analyse.", "are kept by the analysis.")}` : ""}</div>
    ${d.narratives.length ? `<div class="sec">${L("Récits concernés", "Narratives involved")}</div>` + d.narratives.map(x => `<div class="mate"><div><a href="#" class="nar-open" data-n="${x.id}">${esc(x.label)}</a>${x.status ? ` <span class="st st-${esc(x.status)}">${esc(T().status[x.status] || "")}</span>` : ""}</div><span class="chip">${x.n}</span></div>`).join("") : ""}
    ${top.length ? `<div class="sec">${L("Qui publie sur cette région", "Who publishes about this region")}</div><div class="row">${top.map(([s, n]) => `<span class="chip">${esc(s)} · ${n}</span>`).join("")}</div>` : ""}
    <div class="sec">${L("Publications", "Posts")}</div>
    ${d.posts.length ? d.posts.map(p => itemRow(p)).join("") : `<div class="empty">${L("Aucune publication ne cite un lieu de cette région sur la période.", "No post names a place in this region over the period.")}<br><small>${L("La plupart des articles ne citent aucun lieu précis ; ils apparaissent dans le flux en direct mais pas sur la carte.", "Most articles name no precise place; they appear on the live feed but not on the map.")}</small></div>`}
    <div class="row"><button class="mini" id="reglive">${L("Voir dans le flux en direct", "Open in the live feed")}</button></div>
  `);
  $$("#detail .item-open").forEach(a => a.onclick = e => { e.preventDefault(); loadItem(a.dataset.u, back); });
  $$("#detail .nar-open").forEach(a => a.onclick = e => { e.preventDefault(); selected = +a.dataset.n; loadDetail(selected); });
  $("#reglive").onclick = () => { closeDetail(); go("live"); $("#lreg").value = place ? "" : name; $("#lq").value = place || ""; loadLive(); };
}
function whereChip(w, region) {
  if (!w) return "";
  return `<span class="wh wh-${w.kind}" style="${region && REGCOL[region] ? "--rc:" + REGCOL[region] : ""}">${esc(w.label)}</span>`;
}
function itemRow(p) {
  const th = p.image ? `<img class="thumb" loading="lazy" alt="" src="/api/img?url=${encodeURIComponent(p.url)}" onerror="this.classList.add('hide')">` : "";
  const tags = [...(p.themes || []).slice(0, 2).map(t => `<span class="chip">${esc(t)}</span>`), ...(p.countries || []).slice(0, 2).map(t => `<span class="chip off">${esc(t)}</span>`)].join(" ");
  return `<div class="irow${p.image ? " hasimg" : ""}"><div class="it-time"><b>${hm(p.published)}</b><small>${dmy(p.published)}</small></div>
    <div class="it-body"><a href="#" class="item-open" data-u="${esc(p.url)}">${esc(p.title)}</a>
      <small><b>${esc(p.source)}</b>${p.foreign ? ` <span class="fchip">${L("média étranger", "foreign outlet")}</span>` : ""} · ${esc(plat(p.platform))}${p.author ? ` · ✍ ${esc(p.author)}` : ""} · ${ago(p.published)}</small>
      <small>${whereChip(p.where, p.region)} ${tags}</small></div>${th}
    <span class="chip ${p.kept ? "ok" : "off"}" title="${p.kept ? L("Retenue par l’analyse", "Kept by the analysis") : L("Hors filtre", "Filtered out")}">${p.kept ? L("pertinent", "relevant") : L("hors filtre", "filtered")}</span></div>`;
}

async function editOutlet(name, cur, done) {
  const co = prompt(L(`Pays du média « ${name} » :`, `Country of “${name}”:`), cur && cur.country || "Cameroun"); if (co === null) return;
  const ci = prompt(L("Ville du siège (laisser vide si inconnue) :", "Headquarters city (empty if unknown):"), cur && cur.city || ""); if (ci === null) return;
  try { await api("/api/outlets", { method: "POST", body: JSON.stringify({ name, country: co, city: ci, region: CITYREG[ci] || null }) }); toast(L("Média localisé", "Outlet located")); done && done(); } catch (e) { toast(e.message, "err"); }
}

/* ---------- settings page: no file to edit */
const AI_PRESETS = [
  { k: "ollama", name: "Ollama (sur cette machine)", kind: "openai", base_url: "http://localhost:11434/v1", model: "llama3.1", note: L("Gratuit et local : rien ne quitte la machine. Installez Ollama puis `ollama pull llama3.1`.", "Free and local: nothing leaves the machine.") },
  { k: "lmstudio", name: "LM Studio (sur cette machine)", kind: "openai", base_url: "http://localhost:1234/v1", model: "", note: "" },
  { k: "openai", name: "OpenAI", kind: "openai", base_url: "https://api.openai.com/v1", model: "gpt-4o-mini", vision: true },
  { k: "anthropic", name: "Anthropic (Claude)", kind: "anthropic", base_url: "https://api.anthropic.com", model: "claude-sonnet-5-5", vision: true },
  { k: "mistral", name: "Mistral", kind: "openai", base_url: "https://api.mistral.ai/v1", model: "mistral-small-latest" },
  { k: "groq", name: "Groq", kind: "openai", base_url: "https://api.groq.com/openai/v1", model: "llama-3.3-70b-versatile" },
  { k: "openrouter", name: "OpenRouter", kind: "openai", base_url: "https://openrouter.ai/api/v1", model: "" },
  { k: "custom", name: L("Autre serveur compatible OpenAI", "Other OpenAI-compatible server"), kind: "openai", base_url: "http://", model: "" },
];
let AIP = { providers: [], text: "", vision: "" };
async function loadSettings() {
  let d, ai; try { [d, ai] = await Promise.all([api("/api/settings"), api("/api/ai/providers")]); } catch (e) { if (e.message !== "auth") toast(e.message, "err"); return; }
  $("#setgroups").innerHTML = d.groups.map(g => `<div class="sb-panel setgrp" data-g="${g.id}"><div class="ph"><span class="sb-title">${esc(g.label)}</span><span class="stres" data-res="${g.id}"></span></div>
    <div class="setfields">${g.fields.map(f => `<label class="setf"><span>${esc(f.label)}${f.origin === "environnement" ? ` <em class="chip off">${L("défini hors interface", "set outside the interface")}</em>` : ""}</span>
      ${f.kind === "bool" ? `<select data-k="${f.key}"><option value="">${L("Non", "No")}</option><option value="1" ${f.set ? "selected" : ""}>${L("Oui", "Yes")}</option></select>`
        : f.kind === "select" ? `<select data-k="${f.key}"><option value="">—</option>${f.options.map(o => `<option ${f.value === o ? "selected" : ""}>${o}</option>`).join("")}</select>`
        : `<input data-k="${f.key}" type="${f.kind === "password" ? "password" : "text"}" name="argus-${f.key}" autocomplete="${f.kind === "password" ? "new-password" : "off"}" data-lpignore="true" readonly onfocus="this.removeAttribute('readonly')" value="${f.kind === "password" ? "" : esc(f.value || "")}" placeholder="${f.kind === "password" && f.set ? "•••••••• " + L("(déjà renseigné)", "(already set)") : ""}">`}
      ${f.help ? `<small>${esc(f.help)}</small>` : ""}</label>`).join("")}</div>
    <div class="row">${g.id === "email" ? `<input class="stto" placeholder="${L("Adresse qui recevra le test", "Address to receive the test")}">` : ""}<button class="btn stsave">${L("Enregistrer", "Save")}</button>${g.id !== "general" ? `<button class="mini sttest">${L("Tester", "Test")}</button>` : ""}</div></div>`).join("");
  $$("#setgroups .setgrp").forEach(box => {
    const g = box.dataset.g, res = $(`[data-res="${g}"]`, box);
    const collect = () => Object.fromEntries($$("[data-k]", box).map(e => [e.dataset.k, e.value]));
    const save = async () => { await api("/api/settings", { method: "PUT", body: JSON.stringify({ values: collect() }) }); };
    $(".stsave", box).onclick = async () => { try { await save(); toast(L("Réglages enregistrés", "Settings saved")); loadSettings(); } catch (e) { toast(e.message, "err"); } };
    const t = $(".sttest", box);
    if (t) t.onclick = async () => { res.textContent = "…"; try { await save(); const r = await api("/api/settings/test", { method: "POST", body: JSON.stringify({ group: g, to: ($(".stto", box) || {}).value }) }); res.innerHTML = r.results.map(x => `<span class="tech ${x.ok ? "on" : "bad"}">${esc(x.name)} : ${esc(x.detail)}</span>`).join(" "); } catch (e) { res.innerHTML = `<span class="tech bad">${esc(e.message)}</span>`; } };
  });
  AIP = { providers: ai.providers, text: ai.text || "", vision: ai.vision || "" };
  renderAI();
}
const aiLocal = p => { try { const h = new URL(p.base_url).hostname; return h === "localhost" || h === "::1" || h.startsWith("127.") || h.startsWith("10.") || h.startsWith("192.168.") || /^172\.(1[6-9]|2\d|3[01])\./.test(h) || h.endsWith(".local"); } catch { return false; } };
function renderAI() {
  $("#aiintro").textContent = L("Branchez un modèle local (rien ne quitte la machine) ou un service en ligne. Il sert aux analyses de récits, aux résumés et traductions des médias étrangers et à la description d’images. Il n’est consulté que lorsqu’un analyste le demande, et ne reçoit que le texte ou l’image concernés.", "Plug in a local model (nothing leaves the machine) or an online service. It powers narrative analysis, summaries and translations of foreign media and image description. It is only called when an analyst asks, and receives only the text or image concerned.");
  $("#aipreset").innerHTML = AI_PRESETS.map(p => `<option value="${p.k}">${esc(p.name)}</option>`).join("");
  $("#aiadd").textContent = L("Ajouter ce modèle", "Add this model"); $("#aisave").textContent = L("Enregistrer les modèles", "Save models");
  $("#aitxtl").textContent = L("Modèle pour les textes", "Model for text"); $("#aivisl").textContent = L("Modèle pour les images", "Model for images");
  const opts = (sel, vis) => `<option value="">${L("automatique", "automatic")}</option>` + AIP.providers.filter(p => !vis || p.vision).map(p => `<option value="${p.id}" ${p.id === sel ? "selected" : ""}>${esc(p.name)}</option>`).join("");
  $("#aitext").innerHTML = opts(AIP.text, false); $("#aivis").innerHTML = opts(AIP.vision, true);
  $("#aitext").onchange = () => AIP.text = $("#aitext").value; $("#aivis").onchange = () => AIP.vision = $("#aivis").value;
  $("#ailist").innerHTML = AIP.providers.length ? AIP.providers.map((p, i) => `<div class="aip" data-i="${i}"><div class="aihd"><b>${esc(p.name)}</b> <span class="chip ${aiLocal(p) ? "ok" : "off"}">${aiLocal(p) ? L("local", "local") : L("en ligne", "online")}</span><span class="stres" data-ar="${i}"></span></div>
    <div class="setfields"><label class="setf"><span>${L("Adresse du serveur", "Server address")}</span><input data-f="base_url" value="${esc(p.base_url)}"></label>
    <label class="setf"><span>${L("Modèle", "Model")}</span><input data-f="model" list="ml${i}" value="${esc(p.model)}"><datalist id="ml${i}"></datalist></label>
    <label class="setf"><span>${L("Clé API", "API key")}</span><input data-f="api_key" type="password" name="argus-ai-key" autocomplete="new-password" data-lpignore="true" readonly onfocus="this.removeAttribute('readonly')" placeholder="${p.key ? "•••••••• " + L("(déjà renseignée)", "(already set)") : L("aucune (inutile pour un modèle local)", "none (not needed for a local model)")}"></label>
    <label class="setf chk2"><input type="checkbox" data-f="vision" ${p.vision ? "checked" : ""}><span>${L("Comprend les images", "Understands images")}</span></label></div>
    <div class="row"><button class="mini ailm">${L("Lister les modèles", "List models")}</button><button class="mini aitest">${L("Tester", "Test")}</button><button class="mini aidel">${L("Retirer", "Remove")}</button></div></div>`).join("") : `<div class="empty">${L("Aucun modèle branché.", "No model plugged in.")}</div>`;
  const grab = i => { const box = $(`.aip[data-i="${i}"]`); const p = AIP.providers[i]; $$("[data-f]", box).forEach(e => p[e.dataset.f] = e.type === "checkbox" ? e.checked : e.value); if (!p.api_key) p.api_key = ""; return p; };
  $$("#ailist .aip").forEach(box => { const i = +box.dataset.i, res = $(`[data-ar="${i}"]`, box);
    $(".aidel", box).onclick = () => { AIP.providers.splice(i, 1); renderAI(); };
    $(".ailm", box).onclick = async () => { const p = grab(i); try { const r = await api("/api/ai/models", { method: "POST", body: JSON.stringify(p) }); $(`#ml${i}`).innerHTML = r.models.map(m => `<option value="${esc(m)}">`).join(""); res.innerHTML = `<span class="tech on">${r.models.length} ${L("modèles trouvés : cliquez dans la case Modèle", "models found: click the Model box")}</span>`; } catch (e) { res.innerHTML = `<span class="tech bad">${esc(e.message)}</span>`; } };
    $(".aitest", box).onclick = async () => { grab(i); res.textContent = "…"; try { await saveAI(true); const r = await api("/api/ai/test", { method: "POST", body: JSON.stringify({ id: AIP.providers[i].id }) }); res.innerHTML = `<span class="tech on">${L("répond", "answers")} « ${esc(r.answer)} » (${r.ms} ms)</span>`; } catch (e) { res.innerHTML = `<span class="tech bad">${esc(e.message)}</span>`; } };
  });
  $("#aiadd").onclick = () => { const p = AI_PRESETS.find(x => x.k === $("#aipreset").value); $$("#ailist .aip").forEach(b => grab(+b.dataset.i)); AIP.providers.push({ id: "", name: p.name, kind: p.kind, base_url: p.base_url, model: p.model, vision: !!p.vision, key: "", api_key: "" }); renderAI(); if (p.note) toast(p.note); };
  $("#aisave").onclick = async () => { try { $$("#ailist .aip").forEach(b => grab(+b.dataset.i)); await saveAI(); toast(L("Modèles enregistrés", "Models saved")); loadSettings(); } catch (e) { toast(e.message, "err"); } };
}
async function saveAI(keepOpen) {
  await api("/api/ai/providers", { method: "PUT", body: JSON.stringify({ providers: AIP.providers.map(p => ({ id: p.id, name: p.name, kind: p.kind, base_url: p.base_url, model: p.model, api_key: p.api_key, vision: !!p.vision })), text: AIP.text, vision: AIP.vision }) });
  if (keepOpen) { const ai = await api("/api/ai/providers"); AIP.providers.forEach((p, i) => { if (ai.providers[i]) { p.id = ai.providers[i].id; p.api_key = ""; p.key = ai.providers[i].key; } }); }
}

/* ---------- learning from analysts' decisions */
async function loadLearn() {
  let d; try { d = await api("/api/classifier"); } catch (e) { if (e.message !== "auth") toast(e.message, "err"); return; }
  const pct = (v, n) => Math.min(100, Math.round(v / n * 100));
  $("#lrstate").className = "tech " + (d.reliable ? "on" : "off"); $("#lrstate").textContent = d.reliable ? L("modèle actif", "model active") : d.active ? L("modèle trop peu fiable : scores masqués", "model not reliable yet: scores hidden") : L("en attente d’exemples", "waiting for examples");
  $("#lrpos").textContent = `${d.n_pos} / ${d.need}`; $("#lrneg").textContent = `${d.n_neg} / ${d.need}`;
  $("#lrposb").style.width = pct(d.n_pos, d.need) + "%"; $("#lrnegb").style.width = pct(d.n_neg, d.need) + "%";
  $("#lrlead").textContent = d.active && !d.reliable ? L(`Le modèle est entraîné mais sa justesse mesurée par validation croisée (${Math.round(d.cv.accuracy * 100)} %) est sous le seuil de ${Math.round(d.min_accuracy * 100)} % : aucun score n’est affiché. Qualifiez davantage de récits, en variant les sujets.`, `The model is fitted but its cross-validated accuracy (${Math.round(d.cv.accuracy * 100)} %) is under the ${Math.round(d.min_accuracy * 100)} % bar: no score is shown. Qualify more narratives, on varied topics.`) : d.reliable
    ? L("Le modèle lit le sens de chaque publication et estime la probabilité qu’un récit soit de la désinformation, d’après les récits que vos analystes ont qualifiés. Il se réentraîne à chaque qualification.", "The model reads the meaning of each post and estimates the chance a narrative is disinformation, from the narratives your analysts qualified. It refits at every qualification.")
    : L(`Aucun score n’est affiché tant que le modèle n’a pas vu au moins ${d.need} récits de chaque sorte : un score calculé sur trop peu d’exemples serait trompeur. Qualifiez des récits (vrai, faux, trompeur) ; chaque décision l’entraîne.`, `No score is shown until the model has seen at least ${d.need} narratives of each kind: a score from too few examples would mislead. Qualify narratives (true, false, misleading); each decision trains it.`);
  $("#lrmetrics").innerHTML = d.active && d.cv ? `<div><b>${Math.round(d.cv.accuracy * 100)} %</b><span>${L("justesse (validation croisée)", "accuracy (cross-validated)")}</span></div><div><b>${Math.round(d.cv.precision * 100)} %</b><span>${L("précision sur « désinformation »", "precision on “disinformation”")}</span></div><div><b>${Math.round(d.cv.recall * 100)} %</b><span>${L("rappel sur « désinformation »", "recall on “disinformation”")}</span></div><div><b>${d.trained ? hm(d.trained) : "–"}</b><span>${L("dernier entraînement", "last fit")}</span></div>` : "";
  $("#lrnote").textContent = d.reliable ? L("Les récits sur lesquels le modèle hésite le plus : les qualifier lui apprend le plus.", "The narratives the model is least sure about: qualifying them teaches it the most.") : L("Les plus gros récits non qualifiés. Mélangez vrais et faux pour démarrer.", "The biggest unqualified narratives. Mix true and false ones to start.");
  $("#lrsug").innerHTML = d.suggestions.length ? d.suggestions.map(x => `<div class="mate"><div><a href="#" class="nar-open" data-n="${x.id}">${esc(x.label)}</a><br><small>${x.posts} ${T().postsw}</small></div>${x.p != null ? `<span class="sim ${x.p >= 70 ? "hi" : x.p >= 40 ? "mid" : "lo"}">${x.p} %</span>` : ""}</div>`).join("") : `<div class="empty">${L("Tous les récits sont qualifiés.", "Every narrative is qualified.")}</div>`;
  $$("#lrsug .nar-open").forEach(a => a.onclick = e => { e.preventDefault(); selected = +a.dataset.n; loadDetail(selected); });
  $("#lrtrain").onclick = async () => { try { await api("/api/classifier/train", { method: "POST" }); toast(L("Modèle recalculé", "Model refitted")); loadLearn(); } catch (e) { toast(e.message, "err"); } };
}

/* ---------- live wire: every article read from the followed media */
let LIVE = { seen: new Set(), timer: null, items: [], f: {} };
const PREV = {};
function tweenNum(el, to) { const from = +el.textContent || 0; if (from === to) { el.textContent = to; return; } const t0 = performance.now(); el.classList.add("bump"); setTimeout(() => el.classList.remove("bump"), 900); const f = t => { const k = Math.min(1, (t - t0) / 700); el.textContent = Math.round(from + (to - from) * (1 - Math.pow(1 - k, 3))); if (k < 1) requestAnimationFrame(f); }; requestAnimationFrame(f); }
// Bars, columns and donut arcs are drawn at their previous size, then released to the new one so they glide (CSS transitions).
function glide(root) { requestAnimationFrame(() => requestAnimationFrame(() => $$("[data-w],[data-s],[data-d]", root).forEach(e => { if (e.dataset.w) e.style.width = e.dataset.w + "%"; if (e.dataset.s) e.style.transform = `scaleY(${e.dataset.s})`; if (e.dataset.d) e.style.strokeDasharray = e.dataset.d; }))); }
async function loadLive() {
  if (!$("#lsrc").dataset.ready) {
    $("#lsrc").dataset.ready = 1;
    REGIONS.forEach(r => $("#lreg").add(new Option(r, r)));
    ["#lsrc", "#lreg", "#lhrs", "#lrel", "#limg"].forEach(id => $(id).onchange = () => loadLive());
    $("#lq").oninput = () => drawLive();
    $("#lrefresh").onclick = async () => { const b = $("#lrefresh"), t0 = b.textContent; b.disabled = true; b.textContent = T().collecting; try { const r = await api("/api/collect", { method: "POST" }); toast(`${r.fetched} ${L("articles lus", "items read")}, ${r.added} ${L("nouveaux retenus", "new kept")}`); } catch (e) { toast(e.message, "err"); } b.disabled = false; b.textContent = t0; loadLive(true); };
  }
  clearInterval(LIVE.timer); clearInterval(LIVE.tick);
  LIVE.timer = setInterval(async () => { if ($("#v-live").classList.contains("hidden") || LIVE.busy) return; try { const p = await api("/api/pulse"); const sig = `${p.last}|${p.h1}|${p.h24}`; if (LIVE.sig && sig !== LIVE.sig) loadLive(true); LIVE.sig = sig; } catch {} }, 5000);
  LIVE.tick = setInterval(() => { if (LIVE.at) $("#liveago").textContent = `${L("mis à jour il y a", "updated")} ${Math.round((Date.now() - LIVE.at) / 1000)} s`; }, 1000);
  const p = new URLSearchParams({ hours: $("#lhrs").value, limit: 300 });
  if ($("#lsrc").value) p.set("source", $("#lsrc").value); if ($("#lreg").value) p.set("region", $("#lreg").value); if ($("#lrel").checked) p.set("relevant", "true"); if ($("#limg").checked) p.set("images", "true");
  Object.entries(LIVE.f).forEach(([k, v]) => v && p.set(k, v));
  const fp = new URLSearchParams(p); fp.delete("limit"); fp.delete("images"); fp.delete("relevant");
  let d, m, fa, pu;
  try { pu = await api("/api/pulse"); [d, m, fa] = await Promise.all([api("/api/feed?" + p), api("/api/media"), api("/api/facets?" + fp)]); } catch (e) { if (e.message !== "auth") $("#lfeed").innerHTML = `<div class="empty">${esc(e.message)}</div>`; return; }
  LIVE.at = Date.now(); LIVE.sig = `${pu.last}|${pu.h1}|${pu.h24}`; tweenNum($("#l1h"), d.last_hour); tweenNum($("#l24"), d.last_24h);
  $("#lsrcn").textContent = m.sources.filter(s => s.n24 > 0).length; $("#lcol").textContent = d.last_collect ? ago(d.last_collect) : "–";
  // outlet list in the filter, keeping the current choice
  const cur = $("#lsrc").value; $("#lsrc").length = 1; m.sources.forEach(s => $("#lsrc").add(new Option(`${s.source} (${s.n7})`, s.source))); $("#lsrc").value = cur;
  LIVE.fresh = new Set(d.items.map(i => i.url).filter(u => LIVE.seen.size && !LIVE.seen.has(u)));
  LIVE.items = d.items; d.items.forEach(i => LIVE.seen.add(i.url));
  drawFacets(fa); drawViz(fa); drawLive();
  const mx = Math.max(1, ...m.sources.map(s => s.n7));
  $("#lmedia").innerHTML = m.sources.length ? m.sources.map(s => `<div class="mrow" data-s="${esc(s.source)}"><div class="mn"><b>${esc(s.source)}</b><small>${esc(plat(s.platform))} · ${s.country || s.city ? esc([s.city, s.country].filter(Boolean).join(", ")) : L("origine inconnue", "origin unknown")} · ${L("dernière", "last")} ${hm(s.last)} (${ago(s.last)})${s.reliability ? ` · <span class="relb ${s.reliability.score >= 70 ? "hi" : s.reliability.score >= 40 ? "mid" : "lo"}" title="${L(`${s.reliability.true} récit(s) vrai(s), ${s.reliability.false} faux ou trompeur(s) qualifié(s) par vos analystes`, `${s.reliability.true} true, ${s.reliability.false} false or misleading narratives qualified by your analysts`)}">${L("fiabilité", "reliability")} ${s.reliability.score} %</span>` : ""}</small></div>
    <div class="mb"><i style="width:${Math.max(3, s.n7 / mx * 100)}%"></i></div><div class="mc"><b>${s.n24}</b><small>24 h</small></div><div class="mc"><b>${s.n7}</b><small>7 j</small></div><div class="mc"><b>${s.n7 ? Math.round(s.kept7 * 100 / s.n7) : 0}%</b><small>${L("pert.", "rel.")}</small></div></div>`).join("") : `<div class="empty">${L("Aucune publication : lancez une collecte.", "Nothing yet: run a collection.")}</div>`;
  $$("#lmedia .mrow").forEach(r => r.onclick = () => { $("#lsrc").value = r.dataset.s; loadLive(); });
  const sc = m.social, on = (ok, key) => ok ? `<span class="tech on">${L("actif", "active")}</span>` : `<span class="tech off">${L("inactif", "inactive")}</span> <small>${L("à renseigner dans Réglages", "set it in Settings")}</small>`;
  $("#lsocial").innerHTML = `<div class="frow"><b>YouTube</b>${on(sc.youtube, "YOUTUBE_API_KEY")}</div><div class="frow"><b>Telegram</b>${on(sc.telegram, "TELEGRAM_BOT_TOKEN")}<small>${L("Le robot ne lit que les canaux où il est ajouté comme administrateur.", "The bot only reads channels where it is added as an administrator.")}</small></div>
    <div class="frow"><b>${L("Noms de comptes et signatures", "Account names and bylines")}</b>${sc.accounts_shown ? `<span class="tech on">${L("affichés", "shown")}</span>` : `<span class="tech off">${L("masqués", "hidden")}</span> <small>ARGUS_SHOW_ACCOUNTS=1</small>`}</div>`;
  $("#lfeeds").innerHTML = m.feeds.length ? m.feeds.map(f => `<div class="frow"><span class="tech ${f.ok ? "on" : "bad"}">${esc(f.label)}</span><small>${f.ok ? `${f.items} ${L("articles lus", "items read")}, ${f.kept} ${L("nouveaux retenus", "new kept")}` : `${esc(f.error || L("erreur", "error"))} · ${f.fails} ${L("échec(s) de suite", "failure(s) in a row")}${f.last_ok ? ` · ${L("dernier succès", "last success")} ${ago(f.last_ok)}` : ` · ${L("jamais lu", "never read")}`}`} · ${hm(f.last_fetch)}</small></div>`).join("") : `<div class="empty">${L("Aucun flux lu pour l’instant.", "No feed read yet.")}</div>`;
}
const FACET_LABEL = { origin: L("Origine du média", "Outlet origin"), theme: L("Thèmes", "Themes"), country: L("Pays cités", "Countries named"), region: L("Régions", "Regions"), source: L("Médias", "Outlets"), platform: L("Plateformes", "Platforms") };
function drawFacets(fa) {
  const groups = [["origin", fa.origin.map(x => ({ k: x.k, n: x.n, t: x.k === "foreign" ? L("Médias étrangers", "Foreign outlets") : L("Médias camerounais", "Cameroonian outlets") }))], ["theme", fa.themes], ["country", fa.countries], ["region", fa.regions], ["source", fa.sources.slice(0, 10)], ["platform", fa.platforms.map(x => ({ ...x, t: plat(x.k) }))]];
  const act = Object.entries(LIVE.f).filter(([, v]) => v);
  $("#facets").innerHTML = `<div class="factive"><b>${fa.total}</b> ${L("publications correspondent", "posts match")}${act.length ? ` · ${act.map(([k, v]) => `<button class="fc on" data-clear="${k}">${esc(k === "origin" ? (v === "foreign" ? L("étranger", "foreign") : L("camerounais", "Cameroonian")) : v)} ✕</button>`).join(" ")} <button class="mini" id="fclear">${L("Tout effacer", "Clear all")}</button>` : ` · ${L("cliquez une valeur pour filtrer, les compteurs se recalculent", "click a value to filter, counts update")}`}</div>` +
    groups.filter(([, l]) => l.length).map(([k, l]) => `<div class="fg"><b>${esc(FACET_LABEL[k])}</b><div class="fchips">${l.map(x => `<button class="fc${LIVE.f[k] === x.k ? " on" : ""}" data-f="${k}" data-v="${esc(x.k)}">${esc(x.t || x.k)} <em>${x.n}</em></button>`).join("")}</div></div>`).join("");
  $$("#facets [data-f]").forEach(b => b.onclick = () => { LIVE.f[b.dataset.f] = LIVE.f[b.dataset.f] === b.dataset.v ? "" : b.dataset.v; loadLive(); });
  $$("#facets [data-clear]").forEach(b => b.onclick = () => { LIVE.f[b.dataset.clear] = ""; loadLive(); });
  const fc = $("#fclear"); if (fc) fc.onclick = () => { LIVE.f = {}; loadLive(); };
}
const THCOL = { "Défense": "#45d8ff", "Sécurité": "#ff3b5c", "Politique": "#8a7bff", "Économie": "#ffb020", "Santé": "#2cf5a0", "Sport": "#3ef0a6", "Société": "#7fe0ff", "Infrastructures et climat": "#1e9bff", "Diplomatie": "#c58bff" };
function drawViz(fa) {
  // 1. stacked area per theme over time, with the foreign-outlet line on top
  const H = fa.hourly, K = [...fa.stack_keys, L("Sans thème", "No theme")], W = 640, Ht = 190, pl = 30, pw = W - pl - 6, n = H.length, step = n > 1 ? pw / (n - 1) : pw;
  const tot = fa.stack.map(r => r.reduce((x, y) => x + y, 0)), mx = Math.max(1, ...tot, ...H.map(b => b.foreign));
  const lab = t => fa.bucket >= 86400 ? new Date(t * 1000).toLocaleDateString(lang, { day: "numeric", month: "short" }) : new Date(t * 1000).toLocaleString(lang, { day: "numeric", hour: "2-digit", minute: "2-digit" });
  const X = i => pl + i * step, Y = v => Ht - v / mx * (Ht - 12), col = (k, i) => i === K.length - 1 ? "#4d5f78" : THCOL[k] || "#45d8ff";
  const acc = new Array(n).fill(0), layers = [];
  K.forEach((k, ki) => { const lo = acc.slice(); fa.stack.forEach((r, i) => acc[i] += r[ki]); layers.push({ k, ki, path: acc.map((v, i) => `${i ? "L" : "M"}${X(i).toFixed(1)},${Y(v).toFixed(1)}`).join("") + lo.map((v, i) => `L${X(n - 1 - i).toFixed(1)},${Y(lo[n - 1 - i]).toFixed(1)}`).join("") + "Z" }); });
  $("#vflowl").textContent = `${fa.total} ${L("publications", "posts")} · ${fa.bucket >= 86400 ? L("par jour", "per day") : fa.bucket >= 21600 ? L("par 6 h", "per 6 h") : L("par heure", "per hour")}`;
  $("#vflow").innerHTML = `<svg viewBox="0 0 ${W} ${Ht + 24}" class="vsvg" role="img" aria-label="${L("Publications par thème dans le temps", "Posts by theme over time")}">
    ${[0, .25, .5, .75, 1].map(f => `<line x1="${pl}" x2="${W - 6}" y1="${Y(mx * f)}" y2="${Y(mx * f)}" class="vgrid"/><text x="${pl - 4}" y="${Y(mx * f) + 3}" text-anchor="end" class="vtx">${Math.round(mx * f)}</text>`).join("")}
    <g class="${LIVE.drawn ? "areaup" : "areain"}">${layers.map(l => `<path d="${l.path}" fill="${col(l.k, l.ki)}" fill-opacity=".72" stroke="${col(l.k, l.ki)}" stroke-width="1"/>`).join("")}</g>
    <path d="${H.map((b, i) => `${i ? "L" : "M"}${X(i).toFixed(1)},${Y(b.foreign).toFixed(1)}`).join("")}" fill="none" stroke="var(--amber)" stroke-width="2" stroke-dasharray="5 3"/>
    <circle cx="${X(n - 1)}" cy="${Y(tot[n - 1])}" r="4" class="livepoint"/><circle cx="${X(n - 1)}" cy="${Y(tot[n - 1])}" r="4" class="livering"/>
    ${H.map((b, i) => `<rect x="${X(i) - step / 2}" y="0" width="${Math.max(2, step)}" height="${Ht}" fill="transparent" class="vhit"><title>${lab(b.t)} : ${tot[i]} ${L("publications", "posts")} (${b.foreign} ${L("étrangères", "foreign")})\n${K.map((k, ki) => fa.stack[i][ki] ? `${k} : ${fa.stack[i][ki]}` : "").filter(Boolean).join("\n")}</title></rect>`).join("")}
    <text x="${pl}" y="${Ht + 16}" class="vtx">${lab(H[0].t)}</text><text x="${W - 6}" y="${Ht + 16}" text-anchor="end" class="vtx">${lab(H[n - 1].t)}</text></svg>
    <div class="vleg">${K.map((k, ki) => `<span><i style="background:${col(k, ki)}"></i>${esc(k)}</span>`).join("")}<span><i class="dash"></i>${L("médias étrangers", "foreign outlets")}</span></div>`;
  LIVE.drawn = true;
  // donuts: outlet origin and platform
  const donut = (title, parts) => { const T = parts.reduce((a, p) => a + p.n, 0) || 1; let off = 0; const R = 38, C = 2 * Math.PI * R;
    return `<div class="dn"><svg viewBox="0 0 100 100" class="dsvg"><circle cx="50" cy="50" r="${R}" fill="none" stroke="rgba(var(--line-rgb),.18)" stroke-width="14"/>${parts.map(p => { const len = p.n / T * C, d = `<circle cx="50" cy="50" r="${R}" fill="none" stroke="${p.c}" stroke-width="14" style="stroke-dasharray:${PREV["d" + title + p.t] || "0 " + C.toFixed(2)}" data-d="${len.toFixed(2)} ${(C - len).toFixed(2)}" stroke-dashoffset="${(-off).toFixed(2)}" transform="rotate(-90 50 50)"><title>${esc(p.t)} : ${p.n}</title></circle>`; off += len; PREV["d" + title + p.t] = `${len.toFixed(2)} ${(C - len).toFixed(2)}`; return d; }).join("")}<text x="50" y="54" text-anchor="middle" class="dnum">${T === 1 && !parts.some(p => p.n) ? 0 : T}</text></svg>
      <div><b>${title}</b>${parts.map(p => `<div class="dl"><i style="background:${p.c}"></i>${esc(p.t)} <em>${Math.round(p.n * 100 / T)} %</em></div>`).join("")}</div></div>`; };
  const PC = ["#45d8ff", "#ffb020", "#8a7bff", "#2cf5a0", "#ff3b5c", "#1e9bff"];
  $("#vdon").innerHTML = donut(L("Origine des médias", "Outlet origin"), fa.origin.map(o => ({ t: o.k === "foreign" ? L("étrangers", "foreign") : L("camerounais", "Cameroonian"), n: o.n, c: o.k === "foreign" ? "#ffb020" : "#45d8ff" }))) + donut(L("Plateformes", "Platforms"), fa.platforms.map((p, i) => ({ t: plat(p.k), n: p.n, c: PC[i % PC.length] }))) + donut(L("Pertinence", "Relevance"), [{ t: L("retenues", "kept"), n: LIVE.items.filter(i => i.kept).length, c: "#2cf5a0" }, { t: L("hors filtre", "filtered out"), n: LIVE.items.filter(i => !i.kept).length, c: "#4d5f78" }]);
  glide($("#vdon"));
  // histogram: hour of the day
  const hm2 = Math.max(1, ...fa.hod), hw = 640 / 24;
  $("#vhod").innerHTML = `<svg viewBox="0 0 640 150" class="vsvg" role="img" aria-label="${L("Publications selon l’heure", "Posts by hour")}">${[0, .5, 1].map(f => `<line x1="0" x2="640" y1="${120 - f * 108}" y2="${120 - f * 108}" class="vgrid"/><text x="2" y="${117 - f * 108}" class="vtx">${Math.round(hm2 * f)}</text>`).join("")}
    ${fa.hod.map((v, h) => `<rect class="hrect" x="${h * hw + 2}" y="12" width="${hw - 4}" height="108" rx="2" fill="${v === hm2 ? "var(--acc)" : "rgba(var(--acc-rgb),.5)"}" style="transform:scaleY(${PREV["h" + h] || 0})" data-s="${(v / hm2).toFixed(3)}"><title>${String(h).padStart(2, "0")} h : ${v}</title></rect>${h % 3 === 0 ? `<text x="${h * hw + hw / 2}" y="138" text-anchor="middle" class="vtx">${h} h</text>` : ""}`).join("")}</svg>`;
  fa.hod.forEach((v, h) => PREV["h" + h] = (v / hm2).toFixed(3)); glide($("#vhod"));
  // histogram: busiest outlets
  const sm = Math.max(1, ...fa.sources.map(x => x.n));
  $("#vsrc").innerHTML = fa.sources.slice(0, 8).map(x => `<button class="cbar tb${LIVE.f.source === x.k ? " on" : ""}" data-sr="${esc(x.k)}"><span>${esc(x.k)}</span><i style="width:${PREV["s" + x.k] || 0}%" data-w="${Math.max(4, x.n / sm * 100)}"></i><b>${x.n}</b></button>`).join("") || `<div class="empty">—</div>`;
  fa.sources.slice(0, 8).forEach(x => PREV["s" + x.k] = Math.max(4, x.n / sm * 100)); glide($("#vsrc"));
  $$("#vsrc [data-sr]").forEach(b => b.onclick = () => { LIVE.f.source = LIVE.f.source === b.dataset.sr ? "" : b.dataset.sr; loadLive(); });
  // 2. classification: theme bars, click to filter
  const tm = Math.max(1, ...fa.themes.map(t => t.n));
  $("#vclassl").textContent = fa.unclassified ? `${fa.unclassified} ${L("sans thème", "unclassified")}` : "";
  $("#vclass").innerHTML = fa.themes.length ? fa.themes.map(t => `<button class="cbar tb${LIVE.f.theme === t.k ? " on" : ""}" data-th="${esc(t.k)}"><span>${esc(t.k)}</span><i style="width:${PREV["t" + t.k] || 0}%;background:${THCOL[t.k] || "var(--acc)"}" data-w="${Math.max(4, t.n / tm * 100)}"></i><b>${t.n}</b></button>`).join("") : `<div class="empty">${L("Rien à classer pour ces filtres.", "Nothing to classify for these filters.")}</div>`;
  fa.themes.forEach(t => PREV["t" + t.k] = Math.max(4, t.n / tm * 100)); glide($("#vclass"));
  $$("#vclass [data-th]").forEach(b => b.onclick = () => { LIVE.f.theme = LIVE.f.theme === b.dataset.th ? "" : b.dataset.th; loadLive(); });
  // 3. heat map theme x region
  const ths = [...new Set(fa.cross.map(c => c.t))].sort(), rgs = [...new Set(fa.cross.map(c => c.r))].sort(), cm = Math.max(1, ...fa.cross.map(c => c.n)), g = {};
  fa.cross.forEach(c => g[c.t + "|" + c.r] = c.n);
  $("#vheat").innerHTML = ths.length ? `<div class="heat" style="grid-template-columns:130px repeat(${rgs.length},minmax(26px,1fr))"><span></span>${rgs.map(r => `<small class="hh" title="${esc(r)}">${esc(r === "Non précisée" ? "—" : r.includes("-") ? r.split("-").map(x => x[0]).join("-") : r.slice(0, 4))}</small>`).join("")}${ths.map(t => `<span class="ht">${esc(t)}</span>${rgs.map(r => { const n = g[t + "|" + r] || 0; return `<button class="hc" data-t="${esc(t)}" data-r="${esc(r)}" title="${esc(t)} · ${esc(r)} : ${n}" style="background:rgba(var(--acc-rgb),${n ? .12 + .78 * n / cm : 0})">${n || ""}</button>`; }).join("")}`).join("")}</div>` : `<div class="empty">${L("Pas encore de données.", "No data yet.")}</div>`;
  $$("#vheat .hc").forEach(b => b.onclick = () => { if (!b.textContent) return; LIVE.f.theme = b.dataset.t; if (b.dataset.r !== "Non précisée") $("#lreg").value = b.dataset.r; loadLive(); });
  // 4. gallery of the latest pictures
  const imgs = LIVE.items.filter(i => i.image).slice(0, 12);
  $("#vgall").textContent = imgs.length ? `${imgs.length}` : "";
  $("#vgal").innerHTML = imgs.length ? imgs.map(i => `<a href="#" class="vg item-open" data-u="${esc(i.url)}" title="${esc(i.title)}"><img loading="lazy" alt="" src="/api/img?url=${encodeURIComponent(i.url)}" onerror="this.parentNode.remove()"><span>${esc(i.source)}</span></a>`).join("") : `<div class="empty">${L("Aucune image dans ces publications : la plupart des flux n’en fournissent pas.", "No picture in these posts: most feeds do not provide any.")}</div>`;
  $$("#vgal .item-open").forEach(a => a.onclick = e => { e.preventDefault(); loadItem(a.dataset.u, null); });
}
function drawLive() {
  const q = $("#lq").value.trim().toLowerCase(), list = LIVE.items.filter(i => !q || (i.title + " " + i.source).toLowerCase().includes(q));
  $("#lcount").textContent = `${list.length}${LIVE.items.length >= 300 ? "+" : ""} ${T().postsw}`;
  let day = "";
  $("#lfeed").innerHTML = list.length ? list.map(i => { const dd = dmy(i.published), head = dd !== day ? `<div class="dayhead">${new Date(i.published * 1000).toLocaleDateString(lang, { weekday: "long", day: "numeric", month: "long" })}</div>` : ""; day = dd; return head + itemRow(i).replace('class="irow"', `class="irow${LIVE.fresh && LIVE.fresh.has(i.url) ? " fresh" : ""}"`); }).join("") : `<div class="empty">${L("Aucune publication pour ces critères.", "No post for these filters.")}</div>`;
  $$("#lfeed .item-open").forEach(a => a.onclick = e => { e.preventDefault(); loadItem(a.dataset.u, null); });
}
async function loadAbroad() {
  let d; try { d = await api("/api/abroad"); } catch (e) { if (e.message !== "auth") toast(e.message, "err"); return; }
  $("#abintro").textContent = L("Les médias basés hors du Cameroun sont lus en continu ; seuls les articles qui parlent du Cameroun sont conservés. Cliquez une publication pour la traduire ou la résumer avec l’IA, et pour voir le ton employé envers le pays et ses forces de défense.", "Outlets based outside Cameroon are read continuously; only articles about Cameroon are kept. Open a post to translate or summarise it with AI and read the tone used towards the country and its defence forces.");
  $("#abtot").textContent = `${d.total} ${L("articles", "articles")} · ${d.days} ${L("jours", "days")}`;
  const mx = Math.max(1, ...d.countries.map(c => c.n));
  $("#abc").innerHTML = d.countries.length ? d.countries.map(c => `<div class="cbar"><span>${esc(c.country)}</span><i style="width:${Math.max(4, c.n / mx * 100)}%"></i><b>${c.n}</b></div>`).join("") : `<div class="empty">${L("Aucun article étranger pour l’instant : la prochaine collecte les ramènera.", "No foreign article yet: the next collection will bring them.")}</div>`;
  $("#abth").innerHTML = d.themes.map(t => `<span class="fc">${esc(t.k)} <em>${t.n}</em></span>`).join("");
  $("#abopen").textContent = L("Filtrer le flux sur l’étranger", "Filter the wire on foreign outlets");
  $("#abopen").onclick = () => { LIVE.f = { origin: "foreign" }; $('#nav [data-v="live"]').click(); };
  $("#abl").innerHTML = d.latest.map(i => itemRow({ ...i, foreign: true, where: { label: i.country || "" }, kept: false, platform: "presse", region: null }).replace(/<span class="chip (ok|off)"[^]*?<\/span><\/div>$/, "</div>")).join("");
  $$("#abl .item-open").forEach(a => a.onclick = e => { e.preventDefault(); loadItem(a.dataset.u, null); });
}
const fmtB = n => n == null ? "—" : n > 1e9 ? (n / 1e9).toFixed(1) + " Go" : n > 1e6 ? (n / 1e6).toFixed(1) + " Mo" : Math.round(n / 1e3) + " Ko";
const fmtD = s => s == null ? "—" : s < 120 ? Math.round(s) + " s" : s < 7200 ? Math.round(s / 60) + " min" : s < 172800 ? Math.round(s / 3600) + " h" : Math.round(s / 86400) + " j";
async function loadSystem() {
  let d, v; try { [d, v] = await Promise.all([api("/api/system"), api("/api/audit/verify").catch(() => null)]); } catch (e) { if (e.message !== "auth") toast(e.message, "err"); return; }
  const cell = (k, val, st) => `<div class="syc ${st || ""}"><small>${k}</small><b>${val}</b></div>`;
  const colAge = d.last_collect_age_s, fo = d.feeds.total ? Math.round(d.feeds.ok * 100 / d.feeds.total) : 0;
  $("#sysgrid").innerHTML = [
    cell(L("Dernière collecte", "Last collection"), colAge == null ? "—" : L("il y a ", "") + fmtD(colAge) + (colAge ? "" : ""), colAge == null || colAge > 3600 ? "bad" : "ok"),
    cell(L("Flux qui répondent", "Feeds answering"), `${d.feeds.ok} / ${d.feeds.total} (${fo} %)`, fo < 60 ? "bad" : fo < 85 ? "warn" : "ok"),
    cell(L("Publications lues (24 h)", "Posts read (24 h)"), d.wire_24h), cell(L("Au total sur le flux", "Total on the wire"), d.wire),
    cell(L("Publications analysées", "Analysed posts"), d.posts), cell(L("Récits suivis", "Tracked narratives"), d.narratives),
    cell(L("Regroupement", "Grouping"), d.embeddings ? L("par le sens (modèle local)", "by meaning (local model)") : L("par le vocabulaire", "by vocabulary"), d.embeddings ? "ok" : "warn"),
    cell(L("IA textes", "AI text"), d.ai ? `${esc(d.ai.name)} (${d.ai.local ? L("local", "local") : L("en ligne", "online")})` : L("non configurée", "not set"), d.ai ? "ok" : "warn"),
    cell(L("IA images", "AI images"), d.ai_vision ? esc(d.ai_vision) : L("non configurée", "not set")),
    cell(L("Images comparées", "Pictures compared"), `${d.images.hashed} / ${d.images.total}`),
    cell(L("Base de données", "Database"), fmtB(d.db_bytes)), cell(L("Espace disque libre", "Free disk space"), fmtB(d.disk_free_bytes), d.disk_free_bytes != null && d.disk_free_bytes < 1e9 ? "bad" : ""),
    cell(L("En marche depuis", "Up for"), fmtD(d.uptime_s)), cell(L("Dernière sauvegarde", "Last backup"), d.backup_age_s == null ? L("aucune", "none") : L("il y a ", "") + fmtD(d.backup_age_s), d.backup_age_s == null || d.backup_age_s > 172800 ? "warn" : "ok"),
    v ? cell(L("Journal d’audit", "Audit journal"), v.intact ? `${v.lines} ${L("lignes, chaîne intacte", "lines, chain intact")}` : `${L("ALTÉRÉ à la ligne", "TAMPERED at line")} ${v.broken_at}`, v.intact ? "ok" : "bad") : "",
  ].join("");
  if (!v) return;
  $("#bkintro").textContent = L("Une sauvegarde est faite chaque jour et les 14 dernières sont gardées. Elles sont chiffrées avec la clé du fichier argus.key (à conserver séparément : sans elle, une sauvegarde est illisible). Restauration : « argus restore FICHIER.bak --db data/argus.db » serveur arrêté.", "A backup is made daily and the last 14 are kept. They are encrypted with the key in argus.key (keep it separately: without it a backup is unreadable). Restore: “argus restore FILE.bak --db data/argus.db” with the server stopped.");
  $("#bkmake").textContent = L("Sauvegarder maintenant", "Back up now");
  const b = await api("/api/backups").catch(() => ({ files: [] }));
  $("#bklist").innerHTML = b.files.length ? b.files.map(f => `<div class="frow"><a href="/api/backups/${encodeURIComponent(f.name)}" download><b>${esc(f.name)}</b></a><small>${fmtB(f.size)} · ${new Date(f.ts * 1000).toLocaleString(lang)}</small></div>`).join("") : `<div class="empty">${L("Aucune sauvegarde pour l’instant.", "No backup yet.")}</div>`;
  $("#bkmake").onclick = async () => { try { await api("/api/backups", { method: "POST" }); toast(L("Sauvegarde chiffrée faite", "Encrypted backup done")); loadSystem(); } catch (e) { toast(e.message, "err"); } };
}
const LAYERS = JSON.parse(localStorage.getItem("argus_layers") || "{}");
function layerOn(l) { return l === "light" ? LAYERS.light === true : LAYERS[l] !== false; }
function applyLayers() { $$("#layers button").forEach(b => { const on = layerOn(b.dataset.l); b.classList.toggle("on", on); if (b.dataset.l !== "light" && b.dataset.l !== "rcol") $("#map").classList.toggle("no-" + b.dataset.l, !on); }); document.documentElement.dataset.map = layerOn("light") ? "light" : "dark"; }
$$("#layers button").forEach(b => b.onclick = () => { LAYERS[b.dataset.l] = !layerOn(b.dataset.l); localStorage.setItem("argus_layers", JSON.stringify(LAYERS)); applyLayers(); if (b.dataset.l === "rcol") { if (TM.live) loadDash(true); else tmFrame(TM.i); } });
function closeDetail() { $("#detail").classList.remove("open"); $("#scrim").classList.remove("on"); selected = null; }
$("#scrim").onclick = closeDetail;
document.addEventListener("keydown", e => { if (e.key === "Escape") { closeDetail(); if ($("#cityfx").classList.contains("on")) cityBlur(); } });
$$(".range button").forEach(b => b.onclick = () => { days = +b.dataset.days; localStorage.setItem("argus_days", days); loadDash(); });
function loginMap() {
  $("#loginmap").setAttribute("viewBox", `0 0 ${CMR.w} ${CMR.h}`);
  $("#loginmap").innerHTML = Object.values(CMR.regions).map(r => `<path d="${r.d}"/>`).join("");
}
async function loadDetail(id) {
  const d = await api("/api/narrative/" + id), n = d.narrative, t = T(), max = Math.max(1, ...d.hourly);
  const canQ = me.role !== "lecteur";
  $("#detail").innerHTML = `
    <button class="close" id="dclose" aria-label="Fermer">×</button>
    <div class="kick">${LAST[id] ? (LAST[id].propagating ? t.prop : t.risk[LAST[id].risk]) : ""}</div><h3>${esc(n.label)}</h3>
    <div class="row">${n.status ? `<span class="chip st-${esc(n.status)}">${t.status[n.status] || ""}</span>` : `<span class="chip">${t.unq}</span>`}
      ${n.qualified_by ? `<span class="chip">${t.by} ${esc(n.qualified_by)}</span>` : ""}
      ${n.refutation_url ? `<a class="chip" href="${safeUrl(n.refutation_url)}" target="_blank" rel="noopener noreferrer">${t.refutation} ↗</a>` : ""}</div>
    ${LAST[id] ? `<div class="stats4"><div><b>${LAST[id].volume}</b><span>${t.postsw}</span></div><div><b>${LAST[id].sources}</b><span>${t.srcs}</span></div><div><b>${LAST[id].last_hour}</b><span>${t.lasth}</span></div><div><b>${LAST[id].baseline}</b><span>${t.base}</span></div></div>` : ""}
    ${n.note ? `<div class="note">${esc(n.note)}</div>` : ""}
    ${d.suggestions && d.suggestions.length ? `<div class="sec">${t.sugg}</div>` + d.suggestions.map(r => `<div class="post"><b>${esc(r.title)}</b> <span class="chip">${Math.round(r.similarity * 100)} %</span>
      ${r.url ? `<a href="${safeUrl(r.url)}" target="_blank" rel="noopener noreferrer">↗</a>` : ""}${r.body ? `<small>${esc(r.body.slice(0, 220))}</small>` : ""}</div>`).join("") : ""}
    ${(() => {
      const ps = [...d.posts].reverse(), first = ps[0], last = ps[ps.length - 1];
      if (!first) return "";
      const others = new Set(ps.slice(1).map(p => p.source)); others.delete(first.source);
      const span = Math.max(1, Math.round((last.published - first.published) / 3600));
      const origin = `<div class="origin"><b>${t.origin}</b> ${esc(first.source)} · ${ago(first.published)}${others.size ? `<br><span>${t.spread} ${others.size} ${others.size > 1 ? t.srcs : t.srcs.replace(/s$/, "")} ${t.within} ${span} h</span>` : ""}</div>`;
      return `<div class="sec">${t.timeline} (${ps.length})</div>${origin}<div class="tl">` + ps.map((p, i) => `<div class="ev ${i === 0 ? "first" : ""}"><i></i><div><a href="#" class="item-open" data-u="${esc(p.url)}">${esc(p.title)}</a>
        <small>${esc(p.source)} · ${esc(p.platform)}${p.region ? " · " + esc(p.region) : ""} · ${ago(p.published)}</small></div>
        <div class="evr">${p.sim != null ? `<span class="sim ${p.sim >= 70 ? "hi" : p.sim >= 55 ? "mid" : "lo"}" title="${t.prox}">${p.sim} %</span>` : ""}${canQ && ps.length > 1 ? `<button class="mini det" data-p="${p.id}">${t.detach}</button>` : ""}</div></div>`).join("") + "</div>";
    })()}
    ${d.log.length ? `<div class="sec">${L("Historique des actions", "Action history")}</div>` + d.log.map(l => `<div class="mate"><div><b>${esc(l.action)}</b>${l.detail ? ` <small>${esc(l.detail)}</small>` : ""}<br><small>${esc(l.user)}</small></div><small>${new Date(l.ts * 1000).toLocaleString(lang, { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" })}</small></div>`).join("") : ""}
    <div class="sec">${L("Analyse par IA", "AI analysis")}</div>
    <div id="ainar">${d.ai ? `<div class="aibox">${esc(d.ai.text).replace(/\n/g, "<br>")}<small class="dim"><br>${esc(d.ai.provider)} · ${new Date(d.ai.ts * 1000).toLocaleString(lang)} — ${L("générée par une IA : à vérifier, ne remplace pas un analyste", "AI-generated: verify; it does not replace an analyst")}</small></div>` : ""}</div>
    <div class="row"><button class="mini" id="aigo">${d.ai ? L("Relancer l’analyse IA", "Redo the AI analysis") : L("Analyser avec l’IA", "Analyse with AI")}</button></div>
    <div class="sec">${t.hourly}</div>
    <div class="bars">${d.hourly.map(v => `<i style="height:${Math.max(4, v / max * 100)}%" title="${v}"></i>`).join("")}</div><div class="axisrow"><span>−48 h</span><span>−24 h</span><span>${t.now}</span></div>
    ${d.regions.length ? `<div class="sec">${t.regions}</div><div class="row">${d.regions.map(r => `<span class="chip">${esc(r.region)} · ${r.n}</span>`).join("")}</div>` : ""}
    ${canQ ? `<div class="qual"><div class="sec">${t.qualify}</div>
      ${d.coordination ? `<div class="note warn">${L(`Reprise coordonnée : ${d.coordination.sources} médias ont publié un titre quasi identique en ${d.coordination.span_min} min (similarité moyenne ${d.coordination.similarity} %).`, `Coordinated relay: ${d.coordination.sources} outlets ran a near-identical headline within ${d.coordination.span_min} min (mean similarity ${d.coordination.similarity} %).`)}</div>` : ""}
      ${d.ml != null ? `<div class="mlline"><span>${L("Modèle appris de vos décisions", "Model learned from your decisions")}</span><b class="sim ${d.ml >= 70 ? "hi" : d.ml >= 40 ? "mid" : "lo"}">${d.ml} % ${L("désinformation", "disinformation")}</b></div><small class="dim">${L("Aide à la décision : elle ne remplace pas la qualification d’un analyste.", "Decision aid: it does not replace an analyst’s qualification.")}</small>` : ""}
      <div class="opts">${["vrai", "faux", "trompeur", "a_verifier"].map(s => `<button class="mini ${n.status === s ? "on" : ""}" data-s="${s}">${t.status[s]}</button>`).join("")}</div>
      <input id="qnote" placeholder="${t.note}" value="${esc(n.note || "")}" maxlength="2000">
      <input id="qlink" placeholder="${t.link}" value="${esc(n.refutation_url || "")}">
      <div class="row"><button class="btn" id="qsave">${t.save}</button><button class="mini" id="qclear">${t.clear}</button><span id="qmsg" class="note"></span></div></div>` : ""}
`;
  $$("#detail .item-open").forEach(a => a.onclick = ev => { ev.preventDefault(); loadItem(a.dataset.u, () => loadDetail(id)); });
  $("#aigo").onclick = async () => { const b = $("#aigo"); b.disabled = true; b.textContent = L("Analyse en cours…", "Analysing…"); try { const r = await api("/api/ai/narrative", { method: "POST", body: JSON.stringify({ id }) }); $("#ainar").innerHTML = `<div class="aibox">${esc(r.text).replace(/\n/g, "<br>")}<small class="dim"><br>${esc(r.provider)} — ${L("générée par une IA : à vérifier", "AI-generated: verify")}</small></div>`; } catch (e) { toast(e.message, "err"); } b.disabled = false; b.textContent = L("Relancer l’analyse IA", "Redo the AI analysis"); };
  $$("#detail .det").forEach(b => b.onclick = async () => { try { await api(`/api/post/${b.dataset.p}/detach`, { method: "POST" }); toast(t.detached); loadDash(true); loadDetail(id); } catch (e) { toast(e.message, "err"); } });
  $("#dclose").onclick = closeDetail; $("#detail").classList.add("open"); $("#scrim").classList.add("on");
  if (canQ) {
    let status = n.status;
    $$(".opts button").forEach(b => b.onclick = () => { status = b.dataset.s; $$(".opts button").forEach(x => x.classList.toggle("on", x === b)); });
    const save = async s => { try { await api(`/api/narrative/${id}/qualify`, { method: "POST", body: JSON.stringify({ status: s, note: $("#qnote").value, refutation_url: $("#qlink").value }) }); toast(t.saved); loadDash(true); loadDetail(id); } catch (e) { $("#qmsg").textContent = e.message; } };
    $("#qsave").onclick = () => save(status); $("#qclear").onclick = () => save("");
  }
}
async function runSearch(e) {
  e && e.preventDefault();
  const t = T(), box = $("#sres");
  box.innerHTML = `<div class="note">${t.searching}</div>`;
  const p = new URLSearchParams({ q: $("#sq").value, from: $("#sfrom").value, to: $("#sto").value, platform: $("#splat").value, region: $("#sreg").value });
  try {
    const d = await api("/api/search?" + p);
    box.innerHTML = d.results.length ? `<div class="note">${d.results.length}${d.results.length >= 200 ? "+" : ""} ${t.resw}</div>` + d.results.map(r => `<div class="post"><a href="#" class="item-open" data-u="${esc(r.url)}">${esc(r.title)}</a>
      <small>${esc(r.source)} · ${esc(r.platform)}${r.region ? " · " + esc(r.region) : ""} · ${new Date(r.published * 1000).toLocaleString(lang)}${r.narrative_id ? ` · <a href="#" class="tonar" data-n="${r.narrative_id}">${t.seenar}</a>` : ""}</small></div>`).join("") : `<div class="empty">${t.noresults}<br><small>${t.nohint}</small></div>`;
    $$("#sres .item-open").forEach(a => a.onclick = ev => { ev.preventDefault(); loadItem(a.dataset.u); });
    $$("#sres .tonar").forEach(a => a.onclick = ev => { ev.preventDefault(); selected = +a.dataset.n; loadDetail(selected); });
  } catch (err) { if (err.message !== "auth") box.innerHTML = `<div class="empty">${esc(err.message)}</div>`; }
}
async function loadConfig() {
  const d = await api("/api/config"), adm = me.role === "admin";
  $("#kws").innerHTML = d.keywords.map(k => `<div class="item"><span>${esc(k.term)}</span>${adm ? `<button data-k="${k.id}">✕</button>` : ""}</div>`).join("");
  $("#srcs").innerHTML = d.sources.length ? d.sources.map(s => `<div class="item"><span>${esc(s.name)}<br><small class="note">${esc(s.url)}</small></span>${adm ? `<button data-s="${s.id}">✕</button>` : ""}</div>`).join("") : `<div class="note">—</div>`;
  $("#conn").innerHTML = `<span class="tech ${d.connectors.youtube ? "on" : ""}">YouTube : ${d.connectors.youtube ? T().on_ : T().off_}</span> <span class="tech ${d.connectors.telegram ? "on" : ""}">Telegram : ${d.connectors.telegram ? T().on_ : T().off_}</span>` + (d.connectors.youtube && d.connectors.telegram ? "" : `<br>${T().conn_help}`);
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
  $$("#ulist [data-a]").forEach(b => b.onclick = async () => { try { await api(`/api/users/${b.dataset.a}/active`, { method: "POST", body: JSON.stringify({ active: b.dataset.on === "1" }) }); loadUsers(); } catch (e) { toast(e.message, "err"); } });
}
$("#uform").onsubmit = async e => { e.preventDefault(); try { showEnrol(await api("/api/users", { method: "POST", body: JSON.stringify({ name: $("#un").value, role: $("#ur").value }) })); $("#un").value = ""; loadUsers(); } catch (er) { toast(er.message, "err"); } };
async function loadAlerts() {
  const d = await api("/api/alerts"), t = T();
  $("#achan").innerHTML = `<span class="tech ${d.smtp ? "on" : ""}">E-mail : ${d.smtp ? t.on_ : t.off_}</span> <span class="tech ${d.sms ? "on" : ""}">SMS : ${d.sms ? t.on_ : t.off_}</span> <span class="tech ${d.telegram ? "on" : ""}">Telegram : ${d.telegram ? t.on_ : t.off_}</span> <span class="tech ${d.whatsapp ? "on" : ""}">WhatsApp : ${d.whatsapp ? t.on_ : t.off_}</span>`;
  $("#ahelp").innerHTML = [d.smtp ? "" : t.smtp_help, d.sms ? "" : t.sms_help, d.telegram ? "" : L("Telegram : définir TELEGRAM_BOT_TOKEN dans .env ; l’identifiant de conversation est un nombre (-100…) ou @canal, et le robot doit être membre du groupe ou administrateur du canal.", "Telegram: set TELEGRAM_BOT_TOKEN in .env; the chat id is a number (-100…) or @channel, and the bot must be a group member or channel admin."), d.whatsapp ? "" : L("WhatsApp : définir TWILIO_ACCOUNT_SID, TWILIO_AUTH_TOKEN et TWILIO_WHATSAPP_FROM (expéditeur WhatsApp approuvé par Twilio).", "WhatsApp: set TWILIO_ACCOUNT_SID, TWILIO_AUTH_TOKEN and TWILIO_WHATSAPP_FROM (a Twilio-approved WhatsApp sender).")].filter(Boolean).join("<br>");
  $("#rlist").innerHTML = d.recipients.length ? d.recipients.map(r => `<div class="item"><span>${esc(r.kind.toUpperCase())} · ${esc(r.address)} <small class="note">${esc(r.min_level)}</small></span>
    <span>${r.kind === "email" ? `<label class="chk" title="${L("Reçoit chaque matin le rapport PDF et sa synthèse", "Receives the PDF report and summary every morning")}"><input type="checkbox" data-dl="${r.id}" ${r.daily ? "checked" : ""}><span>${L("rapport quotidien", "daily report")}</span></label> ` : ""}<button class="mini" data-t="${r.id}">${t.test}</button> <button data-d="${r.id}">✕</button></span></div>`).join("") : `<div class="empty">${t.norecip}</div>`;
  $("#alog").innerHTML = d.recent.length ? `<div class="ptitle"><span>${t.sent}</span></div>` + d.recent.map(a => `<div class="item"><span>${esc(a.label)}</span><span class="note">${new Date(a.ts * 1000).toLocaleString(lang)}</span></div>`).join("") : "";
  $$("#rlist [data-dl]").forEach(b => b.onchange = async () => { try { await api(`/api/recipients/${b.dataset.dl}/daily`, { method: "POST", body: JSON.stringify({ active: b.checked }) }); toast(b.checked ? L("Rapport quotidien activé", "Daily report on") : L("Rapport quotidien désactivé", "Daily report off")); } catch (e) { toast(e.message, "err"); b.checked = !b.checked; } });
  $$("#rlist [data-d]").forEach(b => b.onclick = async () => { await api("/api/recipients/" + b.dataset.d, { method: "DELETE" }); loadAlerts(); });
  $$("#rlist [data-t]").forEach(b => b.onclick = async () => { try { await api(`/api/recipients/${b.dataset.t}/test`, { method: "POST" }); b.textContent = "✓"; } catch (e) { toast(e.message, "err"); } });
}
$("#rform").onsubmit = async e => { e.preventDefault(); try { await api("/api/recipients", { method: "POST", body: JSON.stringify({ kind: $("#rk").value, address: $("#ra").value, min_level: $("#rl").value }) }); $("#ra").value = ""; loadAlerts(); } catch (er) { toast(er.message, "err"); } };
async function loadRefs(e) {
  e && e.preventDefault();
  const d = await api("/api/refutations?q=" + encodeURIComponent($("#rsq").value)), t = T();
  $("#rflist").innerHTML = d.refutations.length ? d.refutations.map(r => `<div class="post"><b>${esc(r.title)}</b>
    ${r.url ? `<a href="${safeUrl(r.url)}" target="_blank" rel="noopener noreferrer">↗</a>` : ""}${me.role === "admin" ? ` <button data-x="${r.id}">✕</button>` : ""}
    ${r.body ? `<small>${esc(r.body)}</small>` : ""}<small>${t.by} ${esc(r.by)} · ${new Date(r.created * 1000).toLocaleDateString(lang)}</small>
    <small>${r.validated_by ? `<span class="chip ok">${L("validé par", "validated by")} ${esc(r.validated_by)}</span>` : `<span class="chip off">${L("en attente de validation", "awaiting validation")}</span> ${r.by.toLowerCase() !== me.user.toLowerCase() && me.role !== "lecteur" ? `<button class="mini" data-v="${r.id}">${L("Valider", "Validate")}</button>` : `<span class="dim">${L("doit être validé par une autre personne", "must be validated by someone else")}</span>`}`}</small></div>`).join("") : `<div class="empty">${$("#rsq").value ? t.noresults : t.noref}</div>`;
  $$("#rflist [data-v]").forEach(b => b.onclick = async () => { try { await api(`/api/refutations/${b.dataset.v}/validate`, { method: "POST" }); toast(L("Démenti validé", "Refutation validated")); loadRefs(); } catch (e) { toast(e.message, "err"); } });
  $$("#rflist [data-x]").forEach(b => b.onclick = async () => { await api("/api/refutations/" + b.dataset.x, { method: "DELETE" }); loadRefs(); });
}
$("#rsform").onsubmit = loadRefs;
$("#rfform").onsubmit = async e => { e.preventDefault(); try { await api("/api/refutations", { method: "POST", body: JSON.stringify({ title: $("#rft").value, body: $("#rfb").value, url: $("#rfu").value }) }); $("#rfform").reset(); $("#rsq").value = ""; loadRefs(); } catch (er) { toast(er.message, "err"); } };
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

$("#quick").onkeydown = e => { if (e.key === "Enter" && e.target.value.trim()) { go("search"); $("#sq").value = e.target.value.trim(); runSearch(); e.target.blur(); } };
document.addEventListener("keydown", e => { if (e.key === "/" && !/INPUT|TEXTAREA|SELECT/.test(document.activeElement.tagName) && me) { e.preventDefault(); $("#quick").focus(); } });

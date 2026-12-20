// Load test: node tools/load.mjs http://127.0.0.1:8080 admin 'password' [concurrency=20] [seconds=15]
const [base, user, pass, conc = "20", secs = "15"] = process.argv.slice(2);
const r = await fetch(base + "/api/login", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ user, password: pass }) });
if (!r.ok) { console.error("connexion refusée", r.status); process.exit(1); }
const cookie = r.headers.getSetCookie().map(c => c.split(";")[0]).join("; ");
const paths = ["/api/overview?days=7", "/api/feed?hours=48&limit=300", "/api/facets?hours=48", "/api/media", "/api/timeline?days=7", "/api/abroad", "/api/system"];
const lat = {}; let errors = 0, total = 0; const end = Date.now() + secs * 1000;
async function worker(n) {
  while (Date.now() < end) {
    const p = paths[(n + total) % paths.length], t = performance.now();
    try { const x = await fetch(base + p, { headers: { cookie } }); await x.arrayBuffer(); if (!x.ok) errors++; } catch { errors++; }
    (lat[p] ||= []).push(performance.now() - t); total++;
  }
}
await Promise.all(Array.from({ length: +conc }, (_, i) => worker(i)));
const q = (a, f) => a.sort((x, y) => x - y)[Math.min(a.length - 1, Math.floor(a.length * f))].toFixed(0);
console.log(`${total} requêtes en ${secs} s avec ${conc} clients : ${(total / secs).toFixed(0)} req/s, ${errors} erreur(s)`);
for (const [p, a] of Object.entries(lat)) console.log(`${p.padEnd(32)} n=${String(a.length).padStart(5)}  p50=${q(a, .5)} ms  p95=${q(a, .95)} ms  max=${q(a, 1)} ms`);

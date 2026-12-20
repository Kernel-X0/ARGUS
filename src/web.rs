//! F4 dashboard and F5 search, behind accounts, roles and an audit trail.

use crate::ops;
use crate::{alerts, auth, collect, db, narrative, refutations, report};
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rusqlite::{params, params_from_iter, types::Value as Sql, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct App {
    pub db: Mutex<Connection>,
    pub http: reqwest::Client,
    pub secure_cookie: bool,
    pub no_2fa: bool,
    pub report_dir: std::path::PathBuf,
    pub backup_dir: std::path::PathBuf,
    pub started: i64,
    attempts: Mutex<HashMap<String, (u32, Instant)>>,
}

impl App {
    pub fn new(db: Connection, secure_cookie: bool) -> Self {
        Self { db: Mutex::new(db), http: collect::client(), secure_cookie, no_2fa: false, report_dir: std::path::PathBuf::from("reports"), backup_dir: std::path::PathBuf::from("backups"), started: db::now(), attempts: Mutex::new(HashMap::new()) }
    }
}

pub struct User {
    name: String,
    role: String,
}

type Ctx = Arc<App>;
type Res = Result<Json<Value>, (StatusCode, Json<Value>)>;

fn err(code: StatusCode, msg: &str) -> (StatusCode, Json<Value>) {
    (code, Json(json!({ "error": msg })))
}

fn cookie_token(h: &HeaderMap) -> Option<String> {
    let c = h.get(header::COOKIE)?.to_str().ok()?;
    c.split(';').filter_map(|p| p.trim().strip_prefix("argus_session=")).next().map(str::to_string)
}

fn user_of(app: &App, h: &HeaderMap) -> Result<User, (StatusCode, Json<Value>)> {
    let tok = cookie_token(h).ok_or_else(|| err(StatusCode::UNAUTHORIZED, "connexion requise"))?;
    let c = app.db.lock().unwrap();
    c.query_row(
        "SELECT u.id,u.name,u.role FROM sessions s JOIN users u ON u.id=s.user_id WHERE s.token_hash=?1 AND s.expires>?2 AND u.active=1",
        params![auth::token_hash(&tok), db::now()],
        |r| Ok(User { name: r.get(1)?, role: r.get(2)? }),
    )
    .optional()
    .ok()
    .flatten()
    .ok_or_else(|| err(StatusCode::UNAUTHORIZED, "session expirée"))
}

fn need(app: &App, h: &HeaderMap, roles: &[&str]) -> Result<User, (StatusCode, Json<Value>)> {
    let u = user_of(app, h)?;
    if roles.contains(&u.role.as_str()) {
        Ok(u)
    } else {
        let c = app.db.lock().unwrap();
        db::audit(&c, &u.name, "refus", &format!("droits insuffisants ({})", u.role));
        Err(err(StatusCode::FORBIDDEN, "droits insuffisants"))
    }
}

#[derive(Deserialize)]
struct Login {
    user: String,
    password: String,
    #[serde(default)]
    code: String,
}

async fn login(State(app): State<Ctx>, Json(b): Json<Login>) -> Result<Response, (StatusCode, Json<Value>)> {
    let key = b.user.to_lowercase();
    {
        let mut a = app.attempts.lock().unwrap();
        if let Some((n, since)) = a.get(&key) {
            if *n >= 5 && since.elapsed() < Duration::from_secs(300) {
                return Err(err(StatusCode::TOO_MANY_REQUESTS, "trop d'essais, réessayez dans 5 minutes"));
            }
            if since.elapsed() >= Duration::from_secs(300) {
                a.remove(&key);
            }
        }
    }
    let row = {
        let c = app.db.lock().unwrap();
        c.query_row("SELECT id,pass,role,totp,name FROM users WHERE name=?1 AND active=1", params![b.user.trim()], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
        })
        .optional()
        .ok()
        .flatten()
    };
    // The same work is done whether or not the account exists, and one message covers every failure.
    let dummy = "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$Zm9vYmFyZm9vYmFyZm9vYmFyZm9vYmFyZm9vYmFyZm9vYg";
    let (ok, id, role, name) = match &row {
        Some((id, pass, role, totp, name)) => {
            let p = auth::verify_password(&b.password, pass);
            let t = app.no_2fa || auth::verify_totp(totp, &b.code, db::now() as u64);
            (p && t, *id, role.clone(), name.clone())
        }
        None => {
            let _ = auth::verify_password(&b.password, dummy);
            (false, 0, String::new(), String::new())
        }
    };
    if !ok {
        let mut a = app.attempts.lock().unwrap();
        let e = a.entry(key).or_insert((0, Instant::now()));
        e.0 += 1;
        let c = app.db.lock().unwrap();
        db::audit(&c, b.user.trim(), "connexion refusée", "");
        return Err(err(StatusCode::UNAUTHORIZED, "identifiants ou code invalides"));
    }
    app.attempts.lock().unwrap().remove(&b.user.to_lowercase());
    let token = auth::new_token();
    {
        let c = app.db.lock().unwrap();
        let _ = c.execute("DELETE FROM sessions WHERE expires < ?1", params![db::now()]);
        let _ = c.execute("INSERT INTO sessions(token_hash,user_id,expires) VALUES (?1,?2,?3)", params![auth::token_hash(&token), id, db::now() + 8 * 3600]);
        db::audit(&c, &name, "connexion", &role);
    }
    let cookie = format!("argus_session={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=28800{}", if app.secure_cookie { "; Secure" } else { "" });
    let mut resp = Json(json!({ "user": name, "role": role })).into_response();
    resp.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).unwrap());
    Ok(resp)
}

async fn logout(State(app): State<Ctx>, h: HeaderMap) -> Response {
    if let Some(t) = cookie_token(&h) {
        let c = app.db.lock().unwrap();
        let _ = c.execute("DELETE FROM sessions WHERE token_hash=?1", params![auth::token_hash(&t)]);
    }
    let mut r = Json(json!({ "ok": true })).into_response();
    r.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_static("argus_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0"));
    r
}

async fn me(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let u = user_of(&app, &h)?;
    Ok(Json(json!({ "user": u.name, "role": u.role })))
}

#[derive(Deserialize)]
struct OvQuery {
    days: Option<i64>,
}

async fn overview(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<OvQuery>) -> Res {
    let _ = user_of(&app, &h)?;
    let days = q.days.unwrap_or(1).clamp(1, 7);
    let c = app.db.lock().unwrap();
    let list = narrative::overview_window(&c, days * 86400).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    let now = db::now();
    let span = days * 86400;
    let posts24: i64 = c.query_row("SELECT COUNT(*) FROM posts WHERE published>=?1", params![now - span], |r| r.get(0)).unwrap_or(0);
    let sources: i64 = c.query_row("SELECT COUNT(DISTINCT source) FROM posts WHERE published>=?1", params![now - span], |r| r.get(0)).unwrap_or(0);
    let last: Option<i64> = c.query_row("SELECT MAX(fetched) FROM posts", [], |r| r.get(0)).ok().flatten();
    let alerts = list.iter().filter(|n| n["propagating"] == true).count();
    let high = list.iter().filter(|n| n["risk"] == "élevé").count();
    let prev24: i64 = c.query_row("SELECT COUNT(*) FROM posts WHERE published>=?1 AND published<?2", params![now - 2 * span, now - span], |r| r.get(0)).unwrap_or(0);
    // A narrative with no place named still has an origin: where the outlets that carry it are based.
    let outlets = load_outlets(&c);
    let model = crate::classifier::load(&c).filter(crate::classifier::usable);
    let ml = model.as_ref().map(|m| crate::classifier::score_narratives(&c, m, 0)).unwrap_or_default();
    let mut by_n: std::collections::HashMap<i64, Vec<(String, i64, String)>> = Default::default();
    if let Ok(mut st) = c.prepare("SELECT narrative_id,source,published,title FROM posts WHERE narrative_id IS NOT NULL AND published>=?1") {
        for (n, so, pb, t) in st.query_map(params![now - 7 * 86400], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?))).into_iter().flatten().flatten() {
            by_n.entry(n).or_default().push((so, pb, t));
        }
    }
    let list: Vec<Value> = list
        .into_iter()
        .map(|mut n| {
            if let Some(ps) = by_n.get(&n["id"].as_i64().unwrap_or(0)) {
                if let Some(cd) = narrative::coordination(ps) {
                    n["coordination"] = cd;
                }
            }
            if model.is_some() {
                n["ml"] = json!(ml.get(&n["id"].as_i64().unwrap_or(0)));
            }
            if n["region"].is_null() {
                let id = n["id"].as_i64().unwrap_or(0);
                let rows: Vec<(String, String)> = c
                    .prepare("SELECT DISTINCT source,url FROM posts WHERE narrative_id=?1 LIMIT 40")
                    .and_then(|mut st| st.query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()))
                    .unwrap_or_default();
                let mut countries: Vec<String> = Vec::new();
                for (src, url) in rows {
                    let co = outlets.get(&src).map(|o| o.0.clone()).filter(|x| !x.is_empty()).unwrap_or_else(|| tld_country(&url).to_string());
                    if !co.is_empty() && !countries.contains(&co) {
                        countries.push(co);
                    }
                }
                n["origin"] = json!(if countries.is_empty() { "lieu non cité".to_string() } else { format!("{} · lieu non cité", countries.iter().take(2).cloned().collect::<Vec<_>>().join(" / ")) });
            }
            n
        })
        .collect();
    let mut hourly = vec![0i64; 24];
    if let Ok(mut st) = c.prepare("SELECT (?1-published)/3600, COUNT(*) FROM posts WHERE published>=?1-86400 GROUP BY 1") {
        for (b, n) in st.query_map(params![now], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).into_iter().flatten().flatten() {
            if (0..24).contains(&b) {
                hourly[23 - b as usize] = n;
            }
        }
    }
    let mut daily = vec![0i64; 7];
    if let Ok(mut st) = c.prepare("SELECT (?1-published)/86400, COUNT(*) FROM posts WHERE published>=?1-7*86400 GROUP BY 1") {
        for (b, n) in st.query_map(params![now], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).into_iter().flatten().flatten() {
            if (0..7).contains(&b) {
                daily[6 - b as usize] = n;
            }
        }
    }
    let regions: Vec<Value> = c
        .prepare("SELECT region, COUNT(*) FROM wire WHERE region IS NOT NULL AND published>=?1 GROUP BY region")
        .and_then(|mut st| st.query_map(params![now - span], |r| Ok(json!({ "region": r.get::<_, String>(0)?, "n": r.get::<_, i64>(1)? }))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    // Everything read (the wire), split into articles the analysis kept and the rest: the activity chart shows both.
    let (mut w_hourly, mut w_daily) = (vec![0i64; 24], vec![0i64; 7]);
    if let Ok(mut st) = c.prepare("SELECT published FROM wire WHERE published>=?1-7*86400") {
        for t in st.query_map(params![now], |r| r.get::<_, i64>(0)).into_iter().flatten().flatten() {
            let (h, d) = ((now - t) / 3600, (now - t) / 86400);
            if (0..24).contains(&h) { w_hourly[23 - h as usize] += 1; }
            if (0..7).contains(&d) { w_daily[6 - d as usize] += 1; }
        }
    }
    let mut towns: std::collections::HashMap<String, i64> = Default::default();
    if let Ok(mut st) = c.prepare("SELECT places FROM wire WHERE places<>'' AND published>=?1") {
        for pl in st.query_map(params![now - span], |r| r.get::<_, String>(0)).into_iter().flatten().flatten() {
            for t in pl.split(", ").filter(|t| !t.is_empty()) { *towns.entry(t.to_string()).or_default() += 1; }
        }
    }
    let mut towns: Vec<(String, i64)> = towns.into_iter().collect();
    towns.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let towns: Vec<Value> = towns.into_iter().take(40).map(|(n, k)| json!({ "name": n, "n": k, "region": crate::nlp::places(&n).first().map(|p| p.region) })).collect();
    let wire_total: i64 = c.query_row("SELECT COUNT(*) FROM wire WHERE published>=?1", params![now - span], |r| r.get(0)).unwrap_or(0);
    let wire_placed: i64 = c.query_row("SELECT COUNT(*) FROM wire WHERE region IS NOT NULL AND published>=?1", params![now - span], |r| r.get(0)).unwrap_or(0);
    Ok(Json(json!({
        "feeds_down": c.prepare("SELECT label,last_ok,error FROM feed_status WHERE fails>=3 AND label NOT LIKE 'GDELT%' ORDER BY label").and_then(|mut st| st.query_map([], |r| Ok(json!({ "label": r.get::<_, String>(0)?, "last_ok": r.get::<_, Option<i64>>(1)?, "error": r.get::<_, Option<String>>(2)? }))).map(|r| r.flatten().collect::<Vec<Value>>())).unwrap_or_default(),
        "wire": { "hourly": w_hourly, "daily": w_daily, "total": wire_total, "placed": wire_placed, "towns": towns },
        "kpi": { "posts24": posts24, "prev24": prev24, "narratives": list.len(), "alerts": alerts, "high": high, "sources": sources, "last_collect": last },
        "grouping": if crate::embed::get().is_some() { "embeddings" } else { "lexical" }, "hourly": hourly, "daily": daily, "regions": regions, "days": days,
        "narratives": list,
    })))
}

/// Time machine: the state of the map hour by hour over the last 7 days, rebuilt from publication
/// dates (sliding window of `window` hours). Narratives are the current grouping, not the one
/// that existed at the time.
#[derive(Deserialize)]
struct TlQuery {
    window: Option<i64>,
}

async fn timeline(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<TlQuery>) -> Res {
    let _ = user_of(&app, &h)?;
    let window = q.window.unwrap_or(24).clamp(1, 72) * 3600;
    let now = db::now();
    let end = now - now % 3600 + 3600;
    let steps = 168i64;
    let start = end - steps * 3600;
    let c = app.db.lock().unwrap();
    let posts: Vec<(i64, Option<i64>, Option<String>, String)> = c
        .prepare("SELECT w.published, p.narrative_id, w.region, w.source FROM wire w LEFT JOIN posts p ON p.url=w.url WHERE w.published>=?1 AND w.published<?2 ORDER BY w.published")
        .and_then(|mut st| st.query_map(params![start - window, end], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    let mut frames = Vec::with_capacity(steps as usize);
    let mut used = std::collections::HashSet::new();
    for i in 1..=steps {
        let t = start + i * 3600;
        let mut regions: std::collections::BTreeMap<&str, i64> = Default::default();
        let mut nar: std::collections::HashMap<i64, i64> = Default::default();
        let mut src: std::collections::HashSet<&str> = Default::default();
        let (mut n, mut fresh) = (0i64, 0i64);
        for (pub_t, nid, reg, source) in posts.iter().filter(|p| p.0 > t - window && p.0 <= t) {
            n += 1;
            if *pub_t > t - 3600 {
                fresh += 1;
            }
            src.insert(source.as_str());
            if let Some(r) = reg {
                *regions.entry(r.as_str()).or_default() += 1;
            }
            if let Some(id) = nid {
                *nar.entry(*id).or_default() += 1;
            }
        }
        let mut top: Vec<(i64, i64)> = nar.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        top.truncate(12);
        used.extend(top.iter().map(|x| x.0));
        frames.push(json!({ "t": t, "n": n, "new": fresh, "src": src.len(), "regions": regions, "top": top }));
    }
    let mut labels = serde_json::Map::new();
    for id in used {
        if let Ok(l) = c.query_row("SELECT label FROM narratives WHERE id=?1", params![id], |r| r.get::<_, String>(0)) {
            labels.insert(id.to_string(), json!(l));
        }
    }
    Ok(Json(json!({ "start": start, "end": end, "step": 3600, "window": window / 3600, "frames": frames, "labels": labels })))
}


/// Reliability of each outlet from the narratives analysts qualified: (true narratives + 1) / (qualified + 2),
/// shown only from 3 qualified narratives on. Returns source -> (score %, false/misleading, true).
fn reliability(c: &rusqlite::Connection) -> std::collections::HashMap<String, (i64, i64, i64)> {
    let mut m: std::collections::HashMap<String, (i64, i64)> = Default::default();
    if let Ok(mut st) = c.prepare("SELECT p.source,n.status,COUNT(DISTINCT n.id) FROM posts p JOIN narratives n ON n.id=p.narrative_id WHERE n.status IN ('vrai','faux','trompeur') GROUP BY p.source,n.status") {
        for (so, stt, k) in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))).into_iter().flatten().flatten() {
            let e = m.entry(so).or_default();
            if stt == "vrai" { e.1 += k } else { e.0 += k }
        }
    }
    m.into_iter().filter(|(_, (f, t))| f + t >= 3).map(|(s, (f, t))| (s, ((t + 1) * 100 / (f + t + 2), f, t))).collect()
}

type Outlets = std::collections::HashMap<String, (String, String, Option<String>)>;

fn load_outlets(c: &rusqlite::Connection) -> Outlets {
    c.prepare("SELECT name,country,city,region FROM outlets")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?)))).map(|r| r.flatten().collect()))
        .unwrap_or_default()
}

/// Country guessed from the web address when the outlet is not declared (labelled as such in the interface).
fn tld_country(url: &str) -> &'static str {
    let host = url.split("//").nth(1).unwrap_or(url).split('/').next().unwrap_or("");
    match host.rsplit('.').next().unwrap_or("") {
        "cm" => "Cameroun", "fr" => "France", "be" => "Belgique", "td" => "Tchad", "ma" => "Maroc", "ng" => "Nigeria", "ci" => "Côte d’Ivoire",
        "sn" => "Sénégal", "ch" => "Suisse", "ca" => "Canada", "ga" => "Gabon", "cf" => "Centrafrique", "uk" => "Royaume-Uni", "de" => "Allemagne",
        _ => "",
    }
}

/// Where a publication comes from: the places its text names, else where its outlet is based.
/// `kind` says on what ground, so the interface never presents a guess as a fact.
fn origin(v: &mut Value, towns: &str, outlets: &Outlets) {
    let region = v["region"].as_str().map(String::from);
    let source = v["source"].as_str().unwrap_or("").to_string();
    let url = v["url"].as_str().unwrap_or("").to_string();
    let places: Vec<&str> = towns.split(", ").filter(|t| !t.is_empty()).collect();
    let (mut country, mut city, mut basis) = (String::new(), String::new(), "");
    if let Some((co, ci, _)) = outlets.get(&source) {
        country = co.clone();
        city = ci.clone();
        basis = "déclaré";
    }
    if country.is_empty() {
        let g = tld_country(&url);
        if !g.is_empty() {
            country = g.to_string();
            basis = "domaine";
        }
    }
    let (label, kind) = if !places.is_empty() {
        (format!("{}{}", places.join(", "), region.as_deref().map(|r| format!(" · {r}")).unwrap_or_default()), "texte")
    } else if let Some(r) = &region {
        (r.clone(), "texte")
    } else if !country.is_empty() {
        (format!("lieu non cité · média {}{}", if city.is_empty() { String::new() } else { format!("de {city}, ") }, country), "média")
    } else {
        ("lieu non cité · origine du média inconnue".to_string(), "inconnu")
    };
    v["places"] = json!(places);
    v["where"] = json!({ "label": label, "kind": kind, "country": country, "city": city, "basis": basis });
}

#[derive(Deserialize, Default)]
struct FeedQ {
    source: Option<String>,
    region: Option<String>,
    place: Option<String>,
    theme: Option<String>,
    country: Option<String>,
    /// "local" or "foreign": where the outlet is based
    origin: Option<String>,
    platform: Option<String>,
    images: Option<bool>,
    hours: Option<i64>,
    relevant: Option<bool>,
    limit: Option<i64>,
}

/// One wire row with everything the filters and facets need.
fn wire_rows(c: &rusqlite::Connection, since: i64, outlets: &Outlets) -> Vec<Value> {
    c.prepare(
        "SELECT w.title,w.url,w.source,w.platform,w.region,w.published,w.fetched,p.id IS NOT NULL,p.narrative_id,w.places,w.author,w.scope,w.countries,w.themes,w.image
         FROM wire w LEFT JOIN posts p ON p.url=w.url WHERE w.published>=?1 ORDER BY w.published DESC LIMIT 4000",
    )
    .and_then(|mut st| {
        st.query_map(params![since], |r| {
            let mut v = json!({ "title": r.get::<_, String>(0)?, "url": r.get::<_, String>(1)?, "source": r.get::<_, String>(2)?, "platform": r.get::<_, String>(3)?,
                "region": r.get::<_, Option<String>>(4)?, "published": r.get::<_, i64>(5)?, "fetched": r.get::<_, i64>(6)?, "kept": r.get::<_, bool>(7)?, "narrative_id": r.get::<_, Option<i64>>(8)?,
                "author": r.get::<_, String>(10)?, "scope": r.get::<_, String>(11)?,
                "countries": r.get::<_, String>(12)?.split(", ").filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>(),
                "themes": r.get::<_, String>(13)?.split(", ").filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>(),
                "image": r.get::<_, String>(14)? });
            let towns = r.get::<_, String>(9)?;
            origin(&mut v, &towns, outlets);
            // Foreign = the outlet is based abroad; when unknown, a source read as foreign media.
            // A web-address country (".be") is only a hint: it never makes a Cameroonian portal "foreign" by itself.
            let country = v["where"]["country"].as_str().unwrap_or("").to_string();
            let declared = v["where"]["basis"] == "déclaré";
            v["foreign"] = json!(if declared { country != "Cameroun" } else { v["scope"] == "foreign" && country != "Cameroun" || (v["scope"] == "foreign" && country.is_empty()) });
            Ok(v)
        })
        .map(|r| r.flatten().collect())
    })
    .unwrap_or_default()
}

fn row_matches(v: &Value, q: &FeedQ, skip: &str) -> bool {
    let has = |k: &str, want: &str| v[k].as_array().map_or(false, |a| a.iter().any(|x| x == want));
    let eq = |k: &str, want: &Option<String>| want.as_deref().filter(|w| !w.is_empty()).map_or(true, |w| v[k] == w);
    (skip == "source" || eq("source", &q.source))
        && (skip == "region" || eq("region", &q.region))
        && (skip == "platform" || eq("platform", &q.platform))
        && (skip == "theme" || q.theme.as_deref().filter(|t| !t.is_empty()).map_or(true, |t| has("themes", t)))
        && (skip == "country" || q.country.as_deref().filter(|t| !t.is_empty()).map_or(true, |t| has("countries", t)))
        && (skip == "origin" || match q.origin.as_deref() { Some("foreign") => v["foreign"] == true, Some("local") => v["foreign"] == false, _ => true })
        && (q.place.as_deref().filter(|p| !p.is_empty()).map_or(true, |p| v["places"].as_array().map_or(false, |a| a.iter().any(|x| x == p))))
        && (q.relevant != Some(true) || v["kept"] == true)
        && (q.images != Some(true) || !v["image"].as_str().unwrap_or("").is_empty())
}

/// The wire: every article read from the followed media, newest first, with the hour it was published.
async fn feed(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<FeedQ>) -> Res {
    let _ = user_of(&app, &h)?;
    let now = db::now();
    let since = now - q.hours.unwrap_or(48).clamp(1, 336) * 3600;
    let limit = q.limit.unwrap_or(150).clamp(1, 500) as usize;
    let c = app.db.lock().unwrap();
    let outlets = load_outlets(&c);
    let items: Vec<Value> = wire_rows(&c, since, &outlets).into_iter().filter(|v| row_matches(v, &q, "")).take(limit).map(|mut v| { let has = !v["image"].as_str().unwrap_or("").is_empty(); v["image"] = json!(has); v }).collect();
    let count = |secs: i64| -> i64 { c.query_row("SELECT COUNT(*) FROM wire WHERE published>=?1", params![now - secs], |r| r.get(0)).unwrap_or(0) };
    Ok(Json(json!({ "items": items, "now": now, "last_hour": count(3600), "last_24h": count(86400), "last_collect": c.query_row("SELECT MAX(fetched) FROM wire", [], |r| r.get::<_, Option<i64>>(0)).ok().flatten() })))
}

/// Facets with live counts: each dimension is counted under all the other active filters, so a click always
/// shows what it would leave.
async fn facets(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<FeedQ>) -> Res {
    let _ = user_of(&app, &h)?;
    let since = db::now() - q.hours.unwrap_or(48).clamp(1, 336) * 3600;
    let c = app.db.lock().unwrap();
    let rows = wire_rows(&c, since, &load_outlets(&c));
    let tally = |dim: &str, key: &dyn Fn(&Value) -> Vec<String>| -> Vec<Value> {
        let mut m: std::collections::HashMap<String, i64> = Default::default();
        for v in rows.iter().filter(|v| row_matches(v, &q, dim)) {
            for k in key(v) {
                *m.entry(k).or_default() += 1;
            }
        }
        let mut l: Vec<(String, i64)> = m.into_iter().collect();
        l.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        l.into_iter().take(14).map(|(k, n)| json!({ "k": k, "n": n })).collect()
    };
    let list = |k: &'static str| move |v: &Value| v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let one = |k: &'static str| move |v: &Value| v[k].as_str().map(|x| vec![x.to_string()]).unwrap_or_default();
    let hours = q.hours.unwrap_or(48).clamp(1, 336);
    let bucket: i64 = if hours <= 48 { 3600 } else if hours <= 168 { 6 * 3600 } else { 86400 };
    let now = db::now();
    let first = (since / bucket) * bucket;
    let n = ((now - first) / bucket + 1) as usize;
    let mut series: Vec<(i64, i64, i64)> = (0..n).map(|i| (first + i as i64 * bucket, 0, 0)).collect();
    for v in rows.iter().filter(|v| row_matches(v, &q, "")) {
        let t = v["published"].as_i64().unwrap_or(0);
        if t >= first {
            if let Some(b) = series.get_mut(((t - first) / bucket) as usize) {
                if v["foreign"] == true { b.2 += 1 } else { b.1 += 1 }
            }
        }
    }
    // Per bucket and per theme (stacked-area chart) and posting hour of the day in Cameroon time (UTC+1).
    let matching: Vec<&Value> = rows.iter().filter(|v| row_matches(v, &q, "")).collect();
    let mut tcount: std::collections::HashMap<String, i64> = Default::default();
    for v in &matching {
        for t in v["themes"].as_array().into_iter().flatten().filter_map(|t| t.as_str()) {
            *tcount.entry(t.to_string()).or_default() += 1;
        }
    }
    let mut top: Vec<(String, i64)> = tcount.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let top: Vec<String> = top.into_iter().take(6).map(|x| x.0).collect();
    let mut stack: Vec<Vec<i64>> = vec![vec![0; top.len() + 1]; n];
    let mut hod = [0i64; 24];
    for v in &matching {
        let t = v["published"].as_i64().unwrap_or(0);
        hod[(((t + 3600) / 3600) % 24) as usize] += 1;
        if t < first {
            continue;
        }
        let Some(row) = stack.get_mut(((t - first) / bucket) as usize) else { continue };
        let ths: Vec<usize> = v["themes"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).filter_map(|t| top.iter().position(|x| x == t)).collect();
        if ths.is_empty() {
            *row.last_mut().unwrap() += 1;
        } else {
            for i in ths {
                row[i] += 1;
            }
        }
    }
    // Theme x region heat map under the current filters (themes and regions of the matching posts).
    let mut cross: std::collections::HashMap<(String, String), i64> = Default::default();
    for v in rows.iter().filter(|v| row_matches(v, &q, "")) {
        let r = v["region"].as_str().unwrap_or("Non précisée").to_string();
        for t in v["themes"].as_array().into_iter().flatten().filter_map(|t| t.as_str()) {
            *cross.entry((t.to_string(), r.clone())).or_default() += 1;
        }
    }
    let cross: Vec<Value> = cross.into_iter().map(|((t, r), n)| json!({ "t": t, "r": r, "n": n })).collect();
    let unclassified = rows.iter().filter(|v| row_matches(v, &q, "") && v["themes"].as_array().map_or(true, |a| a.is_empty())).count();
    Ok(Json(json!({
        "hourly": series.into_iter().map(|(t, l, f)| json!({ "t": t, "local": l, "foreign": f })).collect::<Vec<_>>(), "bucket": bucket, "stack_keys": top, "stack": stack, "hod": hod.to_vec(), "cross": cross, "unclassified": unclassified,
        "themes": tally("theme", &list("themes")),
        "countries": tally("country", &list("countries")),
        "regions": tally("region", &one("region")),
        "sources": tally("source", &one("source")),
        "platforms": tally("platform", &one("platform")),
        "origin": tally("origin", &|v: &Value| vec![if v["foreign"] == true { "foreign".to_string() } else { "local".to_string() }]),
        "total": rows.iter().filter(|v| row_matches(v, &q, "")).count(),
    })))
}

/// Per outlet: how much it published, when it last did, and the health of its feed.
async fn media(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = user_of(&app, &h)?;
    let c = app.db.lock().unwrap();
    let now = db::now();
    let sources: Vec<Value> = c
        .prepare(
            "SELECT w.source, w.platform, SUM(w.published>=?1), COUNT(*), MAX(w.published), SUM(p.id IS NOT NULL)
             FROM wire w LEFT JOIN posts p ON p.url=w.url WHERE w.published>=?2 GROUP BY w.source, w.platform ORDER BY SUM(w.published>=?1) DESC, COUNT(*) DESC",
        )
        .and_then(|mut st| {
            st.query_map(params![now - 86400, now - 7 * 86400], |r| {
                Ok(json!({ "source": r.get::<_, String>(0)?, "platform": r.get::<_, String>(1)?, "n24": r.get::<_, i64>(2)?, "n7": r.get::<_, i64>(3)?, "last": r.get::<_, i64>(4)?, "kept7": r.get::<_, i64>(5)? }))
            })
            .map(|r| r.flatten().collect())
        })
        .unwrap_or_default();
    let outlets = load_outlets(&c);
    let rel = reliability(&c);
    let sources: Vec<Value> = sources.into_iter().map(|mut v| { let name = v["source"].as_str().unwrap_or("").to_string(); v["reliability"] = rel.get(&name).map(|r| json!({ "score": r.0, "false": r.1, "true": r.2 })).unwrap_or(Value::Null); let (co, ci, rg) = outlets.get(&name).cloned().unwrap_or_default(); v["country"] = json!(co); v["city"] = json!(ci); v["home_region"] = json!(rg); v }).collect();
    let (yt, tg) = crate::collect::connectors_enabled();
    let feeds: Vec<Value> = c
        .prepare("SELECT label,platform,last_fetch,ok,items,kept,error,fails,last_ok FROM feed_status WHERE platform='rss' ORDER BY ok, label")
        .and_then(|mut st| {
            st.query_map([], |r| Ok(json!({ "label": r.get::<_, String>(0)?, "last_fetch": r.get::<_, i64>(2)?, "ok": r.get::<_, i64>(3)? == 1, "items": r.get::<_, i64>(4)?, "kept": r.get::<_, i64>(5)?, "error": r.get::<_, Option<String>>(6)?, "fails": r.get::<_, i64>(7)?, "last_ok": r.get::<_, Option<i64>>(8)? })))
                .map(|r| r.flatten().collect())
        })
        .unwrap_or_default();
    Ok(Json(json!({ "sources": sources, "feeds": feeds, "now": now, "social": { "youtube": yt, "telegram": tg, "accounts_shown": crate::collect::show_accounts() } })))
}


// ---------------------------------------------------------------- settings edited in the interface
async fn settings_get(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = need(&app, &h, &["admin"])?;
    let fields = crate::settings::fields();
    let groups: Vec<Value> = crate::settings::GROUPS
        .iter()
        .map(|(id, label)| {
            let fs: Vec<Value> = fields
                .iter()
                .filter(|f| f.group == *id)
                .map(|f| {
                    let secret = f.kind == "password";
                    json!({ "key": f.key, "label": f.label, "kind": f.kind, "help": f.help, "options": f.options,
                            "set": crate::settings::get(f.key).is_some(), "origin": crate::settings::origin(f.key),
                            "value": if secret { Value::Null } else { json!(crate::settings::get(f.key).unwrap_or_default()) } })
                })
                .collect();
            json!({ "id": id, "label": label, "fields": fs })
        })
        .collect();
    Ok(Json(json!({ "groups": groups })))
}

#[derive(Deserialize)]
struct SettingsBody {
    values: std::collections::HashMap<String, String>,
}

/// Saves the fields that were filled. An empty secret leaves it unchanged; "__clear__" removes a value.
async fn settings_put(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<SettingsBody>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let fields = crate::settings::fields();
    let c = app.db.lock().unwrap();
    let mut changed = Vec::new();
    for (k, v) in &b.values {
        let Some(f) = fields.iter().find(|f| f.key == k) else { return Err(err(StatusCode::BAD_REQUEST, "réglage inconnu")) };
        if v.len() > 500 || v.contains('\n') {
            return Err(err(StatusCode::BAD_REQUEST, "valeur trop longue ou invalide"));
        }
        if f.kind == "select" && !v.is_empty() && !f.options.contains(&v.as_str()) {
            return Err(err(StatusCode::BAD_REQUEST, "choix inconnu"));
        }
        if f.kind == "password" && v.is_empty() {
            continue;
        }
        crate::settings::set(&c, k, if v == "__clear__" { "" } else { v });
        changed.push(*k == f.key);
        let _ = &changed;
    }
    // Names only: values, and above all secrets, never reach the journal.
    db::audit(&c, &u.name, "réglages modifiés", &b.values.iter().filter(|(_, v)| !(v.is_empty() && fields.iter().any(|f| f.kind == "password"))).map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(", "));
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct TestBody {
    group: String,
    to: Option<String>,
}

async fn settings_test(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<TestBody>) -> Res {
    let _ = need(&app, &h, &["admin"])?;
    let mut results: Vec<Value> = Vec::new();
    let mut push = |name: &str, r: Result<String, String>| results.push(json!({ "name": name, "ok": r.is_ok(), "detail": r.unwrap_or_else(|e| e) }));
    let ch = alerts::channels();
    match b.group.as_str() {
        "email" => {
            let to = b.to.unwrap_or_default();
            push("E-mail", match (&ch.smtp, alerts::valid_email(to.trim())) {
                (None, _) => Err("Renseignez au moins le serveur et l’adresse d’expédition".into()),
                (_, false) => Err("Indiquez l’adresse qui doit recevoir le message de test".into()),
                (Some(s), true) => alerts::send_email(s, to.trim(), "[ARGUS] Message de test", "Message de test : l’envoi d’e-mails fonctionne.").await.map(|_| format!("message envoyé à {}", alerts::mask(to.trim()))),
            });
        }
        "sms" => {
            match &ch.whatsapp.clone().or_else(|| match &ch.sms { Some(alerts::Sms::Twilio { sid, token, from }) => Some((sid.clone(), token.clone(), from.clone())), _ => None }) {
                Some((sid, token, _)) => {
                    let r = app.http.get(format!("https://api.twilio.com/2010-04-01/Accounts/{sid}.json")).basic_auth(&sid, Some(&token)).send().await;
                    push("Twilio", match r { Ok(r) if r.status().is_success() => Ok("compte reconnu".into()), Ok(r) => Err(format!("refusé (HTTP {})", r.status().as_u16())), Err(e) => Err(e.without_url().to_string()) });
                }
                None => push("Twilio", Err("Renseignez l’identifiant, le jeton et le numéro d’envoi".into())),
            }
            if let Some(alerts::Sms::Webhook { .. }) = &ch.sms {
                push("Passerelle SMS", Ok("adresse enregistrée (essayez un destinataire SMS pour un envoi réel)".into()));
            }
        }
        "social" => {
            match &ch.telegram {
                Some(t) => {
                    let base = crate::settings::get("TELEGRAM_API_BASE").unwrap_or_else(|| "https://api.telegram.org".into());
                    let r = app.http.get(format!("{base}/bot{t}/getMe")).send().await;
                    push("Telegram", match r { Ok(r) if r.status().is_success() => Ok("robot reconnu".into()), Ok(r) => Err(format!("jeton refusé (HTTP {})", r.status().as_u16())), Err(e) => Err(e.without_url().to_string()) });
                }
                None => push("Telegram", Err("Aucun jeton renseigné".into())),
            }
            match crate::settings::get("YOUTUBE_API_KEY") {
                Some(k) => {
                    let r = app.http.get(format!("https://www.googleapis.com/youtube/v3/videos?part=id&id=dQw4w9WgXcQ&key={k}")).send().await;
                    push("YouTube", match r { Ok(r) if r.status().is_success() => Ok("clé valide".into()), Ok(r) => Err(format!("clé refusée (HTTP {})", r.status().as_u16())), Err(e) => Err(e.without_url().to_string()) });
                }
                None => push("YouTube", Err("Aucune clé renseignée".into())),
            }
        }
        _ => return Err(err(StatusCode::BAD_REQUEST, "groupe inconnu")),
    }
    Ok(Json(json!({ "results": results })))
}

// ---------------------------------------------------------------- AI providers
fn mask_key(k: &str) -> String {
    if k.is_empty() { String::new() } else { "••••••••".into() }
}

async fn ai_providers_get(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = need(&app, &h, &["admin", "analyste"])?;
    let list: Vec<Value> = crate::ai::providers().iter().map(|p| json!({ "id": p.id, "name": p.name, "kind": p.kind, "base_url": p.base_url, "model": p.model, "vision": p.vision, "key": mask_key(&p.api_key), "local": crate::ai::is_local(p) })).collect();
    Ok(Json(json!({ "providers": list, "text": crate::ai::active("text").map(|p| p.id), "vision": crate::ai::active("vision").map(|p| p.id) })))
}

#[derive(Deserialize)]
struct AiProviderIn {
    id: Option<String>,
    name: String,
    kind: String,
    base_url: String,
    model: String,
    api_key: Option<String>,
    vision: Option<bool>,
}

#[derive(Deserialize)]
struct AiConfigBody {
    providers: Vec<AiProviderIn>,
    text: Option<String>,
    vision: Option<String>,
}

/// Replaces the list of providers. A key left as "••••••••" (or absent) keeps the stored one.
async fn ai_providers_put(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<AiConfigBody>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let old = crate::ai::providers();
    let mut out: Vec<crate::ai::Provider> = Vec::new();
    for p in b.providers {
        if !["openai", "anthropic"].contains(&p.kind.as_str()) || p.name.trim().is_empty() || p.model.trim().is_empty() || !(p.base_url.starts_with("http://") || p.base_url.starts_with("https://")) {
            return Err(err(StatusCode::BAD_REQUEST, "chaque modèle demande un nom, un type, une adresse http(s) et un nom de modèle"));
        }
        let id = p.id.filter(|i| !i.is_empty()).unwrap_or_else(|| format!("p{}", &crate::auth::new_token()[..8]));
        let key = match p.api_key.as_deref() {
            Some(k) if !k.is_empty() && !k.starts_with('•') => k.trim().to_string(),
            _ => old.iter().find(|o| o.id == id).map(|o| o.api_key.clone()).unwrap_or_default(),
        };
        out.push(crate::ai::Provider { id, name: p.name.trim().chars().take(60).collect(), kind: p.kind, base_url: p.base_url.trim().to_string(), model: p.model.trim().to_string(), api_key: key, vision: p.vision.unwrap_or(false) });
    }
    let c = app.db.lock().unwrap();
    crate::settings::set(&c, "ai_providers", &serde_json::to_string(&out).unwrap_or_default());
    crate::settings::set(&c, "ai_text", b.text.as_deref().unwrap_or(""));
    crate::settings::set(&c, "ai_vision", b.vision.as_deref().unwrap_or(""));
    db::audit(&c, &u.name, "modèles d’IA modifiés", &out.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "));
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct AiId {
    id: String,
}

async fn ai_test(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<AiId>) -> Res {
    let _ = need(&app, &h, &["admin"])?;
    let p = crate::ai::providers().into_iter().find(|p| p.id == b.id).ok_or_else(|| err(StatusCode::NOT_FOUND, "modèle introuvable"))?;
    let t = std::time::Instant::now();
    match crate::ai::complete(&p, "Réponds par un seul mot.", "Dis « prêt ».", None).await {
        Ok(r) => Ok(Json(json!({ "ok": true, "answer": r.chars().take(80).collect::<String>(), "ms": t.elapsed().as_millis() as u64 }))),
        Err(e) => Err(err(StatusCode::BAD_GATEWAY, &e)),
    }
}

async fn ai_models(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<AiProviderIn>) -> Res {
    let _ = need(&app, &h, &["admin"])?;
    let key = match b.api_key.as_deref() {
        Some(k) if !k.is_empty() && !k.starts_with('•') => k.to_string(),
        _ => crate::ai::providers().into_iter().find(|p| Some(&p.id) == b.id.as_ref()).map(|p| p.api_key).unwrap_or_default(),
    };
    let p = crate::ai::Provider { id: String::new(), name: b.name, kind: b.kind, base_url: b.base_url, model: String::new(), api_key: key, vision: false };
    match crate::ai::models(&p).await {
        Ok(m) => Ok(Json(json!({ "models": m }))),
        Err(e) => Err(err(StatusCode::BAD_GATEWAY, &e)),
    }
}

fn ai_note(c: &rusqlite::Connection, kind: &str, key: &str) -> Value {
    c.query_row("SELECT text,ts,provider FROM ai_notes WHERE kind=?1 AND ref=?2", params![kind, key], |r| Ok(json!({ "text": r.get::<_, String>(0)?, "ts": r.get::<_, i64>(1)?, "provider": r.get::<_, String>(2)? }))).unwrap_or(Value::Null)
}

fn ai_save(c: &rusqlite::Connection, kind: &str, key: &str, text: &str, provider: &str) {
    let _ = c.execute("INSERT INTO ai_notes(kind,ref,text,ts,provider) VALUES (?1,?2,?3,?4,?5) ON CONFLICT(kind,ref) DO UPDATE SET text=?3, ts=?4, provider=?5", params![kind, key, text, db::now(), provider]);
}

#[derive(Deserialize)]
struct AiNarrative {
    id: i64,
}

/// Second opinion on a narrative from the configured model, built only from what ARGUS holds about it.
async fn ai_narrative(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<AiNarrative>) -> Res {
    let u = need(&app, &h, &["admin", "analyste"])?;
    let p = crate::ai::active("text").ok_or_else(|| err(StatusCode::PRECONDITION_FAILED, "Aucun modèle d’IA configuré : ajoutez-en un dans Réglages › Intelligence artificielle"))?;
    let prompt = {
        let c = app.db.lock().unwrap();
        let label: String = c.query_row("SELECT label FROM narratives WHERE id=?1", params![b.id], |r| r.get(0)).map_err(|_| err(StatusCode::NOT_FOUND, "récit introuvable"))?;
        let posts: Vec<(String, i64, String, String)> = c
            .prepare("SELECT source,published,title,summary FROM posts WHERE narrative_id=?1 ORDER BY published LIMIT 14")
            .and_then(|mut st| st.query_map(params![b.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default();
        let rel = reliability(&c);
        let mut t = format!("Récit suivi : « {label} »\n\nPublications (ordre chronologique) :\n");
        for (so, pb, ti, su) in posts {
            let r = rel.get(&so).map(|r| format!(" [fiabilité passée du média : {} %]", r.0)).unwrap_or_default();
            t += &format!("- {} · {}{} : {}{}\n", chrono::DateTime::from_timestamp(pb, 0).map(|d| d.format("%d/%m %H:%M").to_string()).unwrap_or_default(), so, r, ti, if su.is_empty() { String::new() } else { format!(" — {}", su.chars().take(300).collect::<String>()) });
        }
        let refs = refutations::suggest(&c, &label, None, 3);
        if !refs.is_empty() {
            t += "\nDémentis officiels validés proches de ce récit :\n";
            for r in refs {
                t += &format!("- {}\n", r["title"].as_str().unwrap_or(""));
            }
        }
        t + "\nRédige : 1) Résumé en 2 phrases. 2) Affirmations vérifiables. 3) Signaux d'alerte (reprise coordonnée, source unique, ton alarmiste, incohérences). 4) Ce qu'il faudrait vérifier, et auprès de qui. Termine par un niveau de confiance de ton analyse (faible, moyen, élevé)."
    };
    let text = crate::ai::complete(&p, crate::ai::SYSTEM, &prompt, None).await.map_err(|e| err(StatusCode::BAD_GATEWAY, &e))?;
    let c = app.db.lock().unwrap();
    ai_save(&c, "narrative", &b.id.to_string(), &text, &p.name);
    db::nlog(&c, b.id, &u.name, "analyse par IA", &p.name);
    Ok(Json(ai_note(&c, "narrative", &b.id.to_string())))
}

#[derive(Deserialize)]
struct AiItem {
    url: String,
}

/// Summary (and translation) of one article, with the tone towards Cameroon: made for foreign coverage.
async fn ai_item(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<AiItem>) -> Res {
    let _ = need(&app, &h, &["admin", "analyste"])?;
    let p = crate::ai::active("text").ok_or_else(|| err(StatusCode::PRECONDITION_FAILED, "Aucun modèle d’IA configuré : ajoutez-en un dans Réglages › Intelligence artificielle"))?;
    let (title, summary, source): (String, String, String) = {
        let c = app.db.lock().unwrap();
        c.query_row("SELECT title,summary,source FROM wire WHERE url=?1", params![b.url], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|_| err(StatusCode::NOT_FOUND, "publication introuvable"))?
    };
    let prompt = format!("Média : {source}\nTitre : {title}\nRésumé : {}\n\nRéponds en français : 1) Titre et résumé traduits (si le texte est déjà en français, résume-le en une phrase). 2) Les affirmations vérifiables. 3) Le ton envers le Cameroun et ses forces de défense : favorable, neutre ou hostile, en une phrase justifiée par le texte. Ne te base que sur ce texte.", summary.chars().take(800).collect::<String>());
    let text = crate::ai::complete(&p, crate::ai::SYSTEM, &prompt, None).await.map_err(|e| err(StatusCode::BAD_GATEWAY, &e))?;
    let c = app.db.lock().unwrap();
    ai_save(&c, "item", &b.url, &text, &p.name);
    Ok(Json(ai_note(&c, "item", &b.url)))
}

/// Serves an article picture through ARGUS: only addresses already stored on the wire, real image formats only.
async fn img(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<ItemQ>) -> Result<axum::response::Response, (StatusCode, Json<Value>)> {
    let _ = user_of(&app, &h)?;
    let image: String = {
        let c = app.db.lock().unwrap();
        c.query_row("SELECT image FROM wire WHERE url=?1 AND image<>''", params![q.url], |r| r.get(0)).map_err(|_| err(StatusCode::NOT_FOUND, "pas d’image"))?
    };
    let (mime, bytes) = crate::images::load(&app.http, &image).await.map_err(|e| err(StatusCode::BAD_GATEWAY, &e))?;
    Ok(axum::response::Response::builder()
        .header("content-type", mime)
        .header("cache-control", "private, max-age=86400")
        .header("x-content-type-options", "nosniff")
        .header("content-security-policy", "default-src 'none'; sandbox")
        .body(axum::body::Body::from(bytes))
        .unwrap())
}

/// Vision model: describes the picture of an article, with a caution that it is not proof of authenticity.
async fn ai_image(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<AiItem>) -> Res {
    let _ = need(&app, &h, &["admin", "analyste"])?;
    let p = crate::ai::active("vision").ok_or_else(|| err(StatusCode::PRECONDITION_FAILED, "Aucun modèle capable de lire les images : ajoutez-en un dans Réglages › Intelligence artificielle (cochez « Comprend les images »)"))?;
    let image: String = {
        let c = app.db.lock().unwrap();
        c.query_row("SELECT image FROM wire WHERE url=?1 AND image<>''", params![b.url], |r| r.get(0)).map_err(|_| err(StatusCode::NOT_FOUND, "pas d’image"))?
    };
    let (mime, bytes) = crate::images::load(&app.http, &image).await.map_err(|e| err(StatusCode::BAD_GATEWAY, &e))?;
    let prompt = "Décris cette image en français : ce qu'on y voit (personnes, lieu, objets, équipements militaires éventuels, texte lisible), puis propose 5 mots-clés. N'identifie aucune personne par son visage. Indique si l'image semble être une illustration, une capture ou une photographie, et rappelle qu'on ne peut pas prouver son authenticité ni sa date à partir de l'image seule.";
    let text = crate::ai::complete(&p, crate::ai::SYSTEM, prompt, Some((mime, &bytes[..]))).await.map_err(|e| err(StatusCode::BAD_GATEWAY, &e))?;
    let c = app.db.lock().unwrap();
    ai_save(&c, "image", &b.url, &text, &p.name);
    Ok(Json(ai_note(&c, "image", &b.url)))
}

/// What foreign media say about Cameroon: counts by country, latest headlines, themes.
async fn abroad(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<FeedQ>) -> Res {
    let _ = user_of(&app, &h)?;
    let days = q.hours.unwrap_or(168).clamp(24, 336);
    let c = app.db.lock().unwrap();
    let rows: Vec<Value> = wire_rows(&c, db::now() - days * 3600, &load_outlets(&c)).into_iter().filter(|v| v["foreign"] == true).collect();
    let mut by_country: std::collections::HashMap<String, (i64, std::collections::HashSet<String>)> = Default::default();
    let mut themes: std::collections::HashMap<String, i64> = Default::default();
    for v in &rows {
        let k = v["where"]["country"].as_str().filter(|s| !s.is_empty()).unwrap_or("Pays non précisé").to_string();
        let e = by_country.entry(k).or_default();
        e.0 += 1;
        e.1.insert(v["source"].as_str().unwrap_or("").to_string());
        for t in v["themes"].as_array().into_iter().flatten().filter_map(|t| t.as_str()) {
            *themes.entry(t.to_string()).or_default() += 1;
        }
    }
    let mut countries: Vec<Value> = by_country.into_iter().map(|(k, (n, s))| json!({ "country": k, "n": n, "outlets": s.len() })).collect();
    countries.sort_by(|a, b| b["n"].as_i64().cmp(&a["n"].as_i64()));
    let mut th: Vec<(String, i64)> = themes.into_iter().collect();
    th.sort_by(|a, b| b.1.cmp(&a.1));
    let latest: Vec<Value> = rows.iter().take(40).map(|v| json!({ "title": v["title"], "url": v["url"], "source": v["source"], "published": v["published"], "country": v["where"]["country"], "themes": v["themes"], "image": !v["image"].as_str().unwrap_or("").is_empty() })).collect();
    Ok(Json(json!({ "total": rows.len(), "days": days / 24, "countries": countries, "themes": th.into_iter().take(8).map(|(k, n)| json!({ "k": k, "n": n })).collect::<Vec<_>>(), "latest": latest })))
}

// ---------------------------------------------------------------- operations
async fn audit_verify(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = need(&app, &h, &["admin"])?;
    let v = ops::verify(&app.db.lock().unwrap());
    Ok(Json(json!({ "lines": v.lines, "intact": v.broken_at.is_none(), "broken_at": v.broken_at, "head": v.head })))
}

async fn backups_get(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = need(&app, &h, &["admin"])?;
    Ok(Json(json!({ "files": ops::list(&app.backup_dir).into_iter().map(|(n, s, t)| json!({ "name": n, "size": s, "ts": t })).collect::<Vec<_>>() })))
}

async fn backups_make(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let c = app.db.lock().unwrap();
    let f = ops::backup(&c, &app.backup_dir).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    db::audit(&c, &u.name, "sauvegarde chiffrée", &f.file_name().unwrap_or_default().to_string_lossy());
    Ok(Json(json!({ "ok": true })))
}

async fn backup_download(State(app): State<Ctx>, h: HeaderMap, axum::extract::Path(name): axum::extract::Path<String>) -> Result<axum::response::Response, (StatusCode, Json<Value>)> {
    let u = need(&app, &h, &["admin"])?;
    // Only a name that the listing itself produced: no path can be smuggled in.
    if !ops::list(&app.backup_dir).iter().any(|f| f.0 == name) {
        return Err(err(StatusCode::NOT_FOUND, "sauvegarde introuvable"));
    }
    let bytes = std::fs::read(app.backup_dir.join(&name)).map_err(|_| err(StatusCode::NOT_FOUND, "sauvegarde introuvable"))?;
    db::audit(&app.db.lock().unwrap(), &u.name, "sauvegarde téléchargée", &name);
    Ok(axum::response::Response::builder().header("content-type", "application/octet-stream").header("content-disposition", format!("attachment; filename=\"{name}\"")).body(axum::body::Body::from(bytes)).unwrap())
}

/// Health at a glance for the "Système" page.
async fn system(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = need(&app, &h, &["admin", "analyste"])?;
    let now = db::now();
    let (db_bytes, wire, wire24, posts, narr, last_fetch, img_total, img_hashed, feeds_total, feeds_ok, audit_n) = {
        let c = app.db.lock().unwrap();
        let n = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> i64 { c.query_row(sql, p, |r| r.get::<_, Option<i64>>(0)).ok().flatten().unwrap_or(0) };
        (
            n("SELECT page_count*page_size FROM pragma_page_count(), pragma_page_size()", &[]),
            n("SELECT COUNT(*) FROM wire", &[]),
            n("SELECT COUNT(*) FROM wire WHERE published>=?1", &[&(now - 86400)]),
            n("SELECT COUNT(*) FROM posts", &[]),
            n("SELECT COUNT(*) FROM narratives", &[]),
            n("SELECT MAX(fetched) FROM wire", &[]),
            n("SELECT COUNT(*) FROM images", &[]),
            n("SELECT COUNT(*) FROM images WHERE phash IS NOT NULL", &[]),
            n("SELECT COUNT(*) FROM feed_status", &[]),
            n("SELECT COUNT(*) FROM feed_status WHERE ok=1", &[]),
            n("SELECT COUNT(*) FROM audit", &[]),
        )
    };
    let free = free_disk(&app.backup_dir);
    let ai = crate::ai::active("text").map(|p| json!({ "name": p.name, "local": crate::ai::is_local(&p) }));
    Ok(Json(json!({
        "uptime_s": now - app.started, "db_bytes": db_bytes, "wire": wire, "wire_24h": wire24, "posts": posts, "narratives": narr,
        "last_collect_age_s": if last_fetch > 0 { json!(now - last_fetch) } else { Value::Null },
        "feeds": { "total": feeds_total, "ok": feeds_ok }, "images": { "total": img_total, "hashed": img_hashed }, "audit_lines": audit_n,
        "embeddings": crate::embed::get().is_some(), "ai": ai, "ai_vision": crate::ai::active("vision").map(|p| p.name),
        "backup_age_s": ops::latest_age(&app.backup_dir), "backups": ops::list(&app.backup_dir).len(), "disk_free_bytes": free,
        "version": env!("CARGO_PKG_VERSION"),
    })))
}

fn free_disk(dir: &std::path::Path) -> Option<u64> {
    let d = if dir.exists() { dir.to_path_buf() } else { std::path::PathBuf::from(".") };
    let out = std::process::Command::new("df").arg("--output=avail").arg("-B1").arg(&d).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().nth(1)?.trim().parse().ok()
}

/// Cheap heartbeat for the live page: changes whenever something new reached the wire, so the page can redraw at once.
async fn pulse(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = user_of(&app, &h)?;
    let now = db::now();
    let c = app.db.lock().unwrap();
    let (last, n1h, n24h): (Option<i64>, i64, i64) = c
        .query_row("SELECT MAX(fetched), COALESCE(SUM(published>=?1),0), COALESCE(SUM(published>=?2),0) FROM wire WHERE published>=?2", params![now - 3600, now - 86400], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap_or((None, 0, 0));
    Ok(Json(json!({ "last": last, "h1": n1h, "h24": n24h, "now": now })))
}

#[derive(Deserialize)]
struct IngestItem {
    url: String,
    title: String,
    summary: Option<String>,
    source: String,
    platform: Option<String>,
    published: Option<i64>,
    author: Option<String>,
}

#[derive(Deserialize)]
struct IngestBody {
    items: Vec<IngestItem>,
}

/// Entry door for posts collected elsewhere (a data provider, an automation, a licensed X or Facebook feed):
/// `POST /api/ingest` with `Authorization: Bearer $ARGUS_INGEST_TOKEN`. Items go through the same relevance
/// filter, wire and grouping as everything else.
async fn ingest(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<IngestBody>) -> Res {
    use sha2::{Digest, Sha256};
    let token = crate::settings::get("ARGUS_INGEST_TOKEN").filter(|t| t.len() >= 16);
    let Some(token) = token else { return Err(err(StatusCode::SERVICE_UNAVAILABLE, "entrée désactivée : définir ARGUS_INGEST_TOKEN (16 caractères au moins)")) };
    let given = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    // Compare digests so the comparison time does not depend on how many leading characters match.
    let (a, z) = (Sha256::digest(given.as_bytes()), Sha256::digest(token.as_bytes()));
    if a.iter().zip(z.iter()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) != 0 {
        return Err(err(StatusCode::UNAUTHORIZED, "jeton invalide"));
    }
    if b.items.is_empty() || b.items.len() > 200 {
        return Err(err(StatusCode::BAD_REQUEST, "1 à 200 éléments par envoi"));
    }
    let now = db::now();
    let posts: Vec<collect::NewPost> = b
        .items
        .into_iter()
        .filter(|i| (i.url.starts_with("https://") || i.url.starts_with("http://")) && i.url.len() <= 600 && !i.title.trim().is_empty())
        .map(|i| collect::NewPost {
            url: i.url,
            title: crate::nlp::strip_html(&i.title).chars().take(300).collect(),
            summary: crate::nlp::strip_html(&i.summary.unwrap_or_default()).chars().take(600).collect(),
            source: i.source.trim().chars().take(80).collect(),
            platform: match i.platform.as_deref() { Some("x") => "x", Some("facebook") => "facebook", Some("telegram") => "telegram", Some("youtube") => "youtube", Some("rss") => "rss", _ => "presse" },
            published: i.published.unwrap_or(now),
            tags: String::new(),
            author: if collect::show_accounts() { i.author.unwrap_or_default().chars().take(80).collect() } else { String::new() },
            image: String::new(),
        })
        .collect();
    let received = posts.len();
    let (keywords, rules): (Vec<String>, _) = {
        let c = app.db.lock().unwrap();
        let k: Vec<String> = c.prepare("SELECT term FROM keywords WHERE active=1").and_then(|mut st| st.query_map([], |r| r.get(0)).map(|r| r.flatten().collect())).unwrap_or_default();
        let r = crate::nlp::rules(&k);
        (k, r)
    };
    let _ = keywords;
    let (kept, filtered) = collect::store_pub(&app.db.lock().unwrap(), posts, &rules);
    {
        let c = app.db.lock().unwrap();
        db::audit(&c, "ingestion", "envoi reçu", &format!("{received} éléments, {kept} retenus"));
    }
    Ok(Json(json!({ "received": received, "kept": kept, "filtered": filtered })))
}

async fn classifier_status(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = user_of(&app, &h)?;
    let c = app.db.lock().unwrap();
    Ok(Json(crate::classifier::status(&c)))
}

async fn classifier_train(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let u = need(&app, &h, &["admin", "analyste"])?;
    let c = app.db.lock().unwrap();
    let m = crate::classifier::retrain(&c);
    db::audit(&c, &u.name, "modèle réentraîné", if m.is_some() { "actif" } else { "pas assez d’exemples" });
    Ok(Json(crate::classifier::status(&c)))
}

#[derive(Deserialize)]
struct OutletBody {
    name: String,
    country: String,
    city: String,
    region: Option<String>,
}

/// An administrator states where an outlet is based; the interface then shows it on every one of its articles.
async fn set_outlet(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<OutletBody>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let (name, country, city) = (b.name.trim(), b.country.trim(), b.city.trim());
    if name.is_empty() || name.len() > 120 || country.len() > 60 || city.len() > 60 {
        return Err(err(StatusCode::BAD_REQUEST, "nom, pays (60 caractères) ou ville (60 caractères) invalide"));
    }
    let region = b.region.as_deref().map(str::trim).filter(|r| !r.is_empty());
    let c = app.db.lock().unwrap();
    let _ = c.execute(
        "INSERT INTO outlets(name,country,city,region) VALUES (?1,?2,?3,?4) ON CONFLICT(name) DO UPDATE SET country=?2, city=?3, region=?4",
        params![name, country, city, region],
    );
    db::audit(&c, &u.name, "média localisé", &format!("{name} : {city}, {country}"));
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct RegionQ {
    place: Option<String>,
    name: String,
    days: Option<i64>,
}

/// Everything known about one region: what was published about it, by whom, when, and the narratives involved.
async fn region_detail(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<RegionQ>) -> Res {
    let _ = user_of(&app, &h)?;
    let days = q.days.unwrap_or(7).clamp(1, 7);
    let now = db::now();
    let since = now - days * 86400;
    let c = app.db.lock().unwrap();
    let by_place = q.place.as_deref().filter(|p| !p.is_empty());
    let (filter, arg) = match by_place {
        Some(p) => ("(', ' || w.places || ', ') LIKE ?1", format!("%, {p}, %")),
        None => ("w.region=?1", q.name.clone()),
    };
    let outlets = load_outlets(&c);
    let posts: Vec<Value> = c
        .prepare(&format!(
            "SELECT w.title,w.url,w.source,w.platform,w.published,p.id IS NOT NULL,p.narrative_id,w.region,w.places,w.author,w.image,w.themes,w.countries
             FROM wire w LEFT JOIN posts p ON p.url=w.url WHERE {filter} AND w.published>=?2 ORDER BY w.published DESC LIMIT 300"
        ))
        .and_then(|mut st| {
            st.query_map(params![arg, since], |r| {
                let mut v = json!({ "title": r.get::<_, String>(0)?, "url": r.get::<_, String>(1)?, "source": r.get::<_, String>(2)?, "platform": r.get::<_, String>(3)?,
                           "published": r.get::<_, i64>(4)?, "kept": r.get::<_, bool>(5)?, "narrative_id": r.get::<_, Option<i64>>(6)?, "region": r.get::<_, Option<String>>(7)?, "author": r.get::<_, String>(9)?,
                           "image": !r.get::<_, String>(10)?.is_empty(),
                           "themes": r.get::<_, String>(11)?.split(", ").filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>(),
                           "countries": r.get::<_, String>(12)?.split(", ").filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>() });
                origin(&mut v, &r.get::<_, String>(8)?, &outlets);
                Ok(v)
            })
            .map(|r| r.flatten().collect())
        })
        .unwrap_or_default();
    let narratives: Vec<Value> = c
        .prepare(&format!(
            "SELECT n.id,n.label,n.status,COUNT(*) FROM wire w JOIN posts p ON p.url=w.url JOIN narratives n ON n.id=p.narrative_id
             WHERE {filter} AND w.published>=?2 GROUP BY n.id ORDER BY COUNT(*) DESC LIMIT 10"
        ))
        .and_then(|mut st| {
            st.query_map(params![arg, since], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "label": r.get::<_, String>(1)?, "status": r.get::<_, Option<String>>(2)?, "n": r.get::<_, i64>(3)? })))
                .map(|r| r.flatten().collect())
        })
        .unwrap_or_default();
    let mut daily = vec![0i64; days as usize];
    for p in &posts {
        let b = ((now - p["published"].as_i64().unwrap_or(now)) / 86400).clamp(0, days - 1);
        daily[(days - 1 - b) as usize] += 1;
    }
    Ok(Json(json!({ "region": q.name, "place": by_place, "days": days, "posts": posts, "narratives": narratives, "daily": daily, "now": now })))
}

#[derive(Deserialize)]
struct ItemQ {
    url: String,
}

fn guess_lang(text: &str) -> &'static str {
    let flat = crate::nlp::strip_accents(&text.to_lowercase());
    let words: Vec<&str> = flat.split(|c: char| !c.is_alphabetic()).collect();
    let count = |list: &[&str]| words.iter().filter(|w| list.contains(w)).count();
    let fr = count(&["le", "la", "les", "des", "du", "de", "et", "est", "un", "une", "pour", "dans", "sur", "au", "aux", "que", "qui", "par", "avec", "en"]);
    let en = count(&["the", "of", "and", "to", "in", "is", "for", "on", "that", "with", "at", "by", "as", "from", "are"]);
    if fr == 0 && en == 0 {
        "?"
    } else if fr >= en {
        "fr"
    } else {
        "en"
    }
}

/// Atomic view of one publication: identity, exact times, content, why ARGUS kept it, where it sits in its
/// narrative, who else published the same thing, and what its outlet usually does.
async fn item_detail(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<ItemQ>) -> Res {
    let _ = user_of(&app, &h)?;
    let c = app.db.lock().unwrap();
    let row = c
        .query_row("SELECT title,url,source,platform,region,published,fetched,summary,tags FROM wire WHERE url=?1", params![q.url], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, i64>(5)?, r.get::<_, i64>(6)?, r.get::<_, String>(7)?, r.get::<_, String>(8)?))
        })
        .or_else(|_| {
            c.query_row("SELECT title,url,source,platform,region,published,fetched,summary,'' FROM posts WHERE url=?1", params![q.url], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, i64>(5)?, r.get::<_, i64>(6)?, r.get::<_, String>(7)?, r.get::<_, String>(8)?))
            })
        })
        .map_err(|_| err(StatusCode::NOT_FOUND, "publication introuvable"))?;
    let (title, url, source, platform, region, published, fetched, summary, tags) = row;
    let text = format!("{title} {summary}");
    let domain = url.split("//").nth(1).unwrap_or(&url).split('/').next().unwrap_or("").to_string();
    let post: Option<(i64, Option<i64>, Option<Vec<u8>>)> = c.query_row("SELECT id,narrative_id,emb FROM posts WHERE url=?1", params![url], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok();
    // Which tracked keywords make this text relevant.
    let terms: Vec<String> = c
        .prepare("SELECT term FROM keywords WHERE active=1 ORDER BY term")
        .and_then(|mut st| st.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    let matched: Vec<&String> = terms.iter().filter(|t| crate::nlp::relevant(&crate::nlp::rules(std::slice::from_ref(*t)), &title, &summary, true)).collect();
    let region_why = crate::nlp::region_term(&text).map(|(k, r)| json!({ "term": k, "region": r }));
    let my_emb = post.as_ref().and_then(|p| p.2.as_ref()).and_then(|b| crate::embed::from_blob(b));

    // Narrative context.
    let mut narrative = Value::Null;
    if let Some((pid, Some(nid), _)) = &post {
        if let Ok((label, status, note, by)) = c.query_row("SELECT label,status,note,qualified_by FROM narratives WHERE id=?1", params![nid], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?))) {
            let centre = c.query_row("SELECT emb FROM narratives WHERE id=?1", params![nid], |r| r.get::<_, Option<Vec<u8>>>(0)).ok().flatten().and_then(|b| crate::embed::from_blob(&b));
            let mates: Vec<(i64, String, String, String, i64, Option<Vec<f32>>)> = c
                .prepare("SELECT id,title,url,source,published,emb FROM posts WHERE narrative_id=?1 ORDER BY published")
                .and_then(|mut st| st.query_map(params![nid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get::<_, Option<Vec<u8>>>(5)?.and_then(|b| crate::embed::from_blob(&b))))).map(|r| r.flatten().collect()))
                .unwrap_or_default();
            let rank = mates.iter().position(|m| m.0 == *pid).map(|i| i + 1).unwrap_or(0);
            let sources: std::collections::HashSet<&str> = mates.iter().map(|m| m.3.as_str()).collect();
            let sim_centre = my_emb.as_ref().zip(centre.as_ref()).map(|(a, b)| (crate::embed::cos(a, b) * 100.0).round() as i64);
            let first = mates.first().map(|m| json!({ "source": m.3, "published": m.4, "title": m.1 }));
            let others: Vec<Value> = mates
                .iter()
                .filter(|m| m.0 != *pid)
                .map(|m| json!({ "title": m.1, "url": m.2, "source": m.3, "published": m.4, "sim": my_emb.as_ref().zip(m.5.as_ref()).map(|(a, b)| (crate::embed::cos(a, b) * 100.0).round() as i64) }))
                .take(12)
                .collect();
            narrative = json!({ "id": nid, "label": label, "status": status, "note": note, "qualified_by": by, "rank": rank, "total": mates.len(), "sources": sources.len(), "sim_centre": sim_centre, "first": first, "others": others });
        }
    }

    // Near-identical titles published elsewhere (token cosine), the signature of a story being relayed.
    let mine = crate::nlp::vector(&title, "", &Default::default());
    let mut twins: Vec<(f32, Value)> = c
        .prepare("SELECT title,url,source,published FROM wire WHERE published>=?1 AND url<>?2 ORDER BY published DESC LIMIT 4000")
        .and_then(|mut st| st.query_map(params![published - 7 * 86400, url], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))).map(|r| r.flatten().collect::<Vec<_>>()))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(t, u, so, pb)| {
            let sim = crate::nlp::cosine(&mine, &crate::nlp::vector(&t, "", &Default::default()));
            (sim >= 0.6).then(|| (sim, json!({ "title": t, "url": u, "source": so, "published": pb, "sim": (sim * 100.0).round() as i64 })))
        })
        .collect();
    twins.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let twins: Vec<Value> = twins.into_iter().take(8).map(|x| x.1).collect();

    // The outlet: volume, last activity, neighbours in time.
    let now = db::now();
    let (n24, n7, last): (i64, i64, Option<i64>) = c
        .query_row("SELECT COALESCE(SUM(published>=?2),0),COUNT(*),MAX(published) FROM wire WHERE source=?1 AND published>=?3", params![source, now - 86400, now - 7 * 86400], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap_or((0, 0, None));
    let kept7: i64 = c.query_row("SELECT COUNT(*) FROM wire w JOIN posts p ON p.url=w.url WHERE w.source=?1 AND w.published>=?2", params![source, now - 7 * 86400], |r| r.get(0)).unwrap_or(0);
    let near = |sql: &str| -> Value { c.query_row(sql, params![source, published], |r| Ok(json!({ "title": r.get::<_, String>(0)?, "url": r.get::<_, String>(1)?, "published": r.get::<_, i64>(2)? }))).unwrap_or(Value::Null) };
    let prev = near("SELECT title,url,published FROM wire WHERE source=?1 AND published<?2 ORDER BY published DESC LIMIT 1");
    let next = near("SELECT title,url,published FROM wire WHERE source=?1 AND published>?2 ORDER BY published ASC LIMIT 1");
    let feed: Option<(i64, i64, Option<String>)> = c.query_row("SELECT last_fetch,ok,error FROM feed_status WHERE label=?1", params![source], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok();

    let words = text.split_whitespace().count();
    let (towns, author): (String, String) = c.query_row("SELECT places,author FROM wire WHERE url=?1", params![url], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or_default();
    let all_places: Vec<Value> = crate::nlp::places(&text).iter().map(|p| json!({ "name": p.name, "region": p.region, "is_region": p.is_region })).collect();
    let outlets = load_outlets(&c);
    let (image, scope, countries, themes): (String, String, String, String) = c.query_row("SELECT image,scope,countries,themes FROM wire WHERE url=?1", params![url], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap_or_default();
    let same_img: Vec<Value> = if image.is_empty() { Vec::new() } else { crate::images::same_picture(&c, &image, &url).into_iter().map(|(u, t, so, pb, d)| json!({ "url": u, "title": t, "source": so, "published": pb, "distance": d })).collect() };
    let mut origin_v = json!({ "region": region, "source": source, "url": url });
    origin(&mut origin_v, &towns, &outlets);
    Ok(Json(json!({ "has_image": !image.is_empty(), "same_image": same_img, "ai_image": ai_note(&c, "image", &url), "vision_ready": crate::ai::active("vision").is_some(), "scope": scope, "countries": countries.split(", ").filter(|x| !x.is_empty()).collect::<Vec<_>>(), "themes": themes.split(", ").filter(|x| !x.is_empty()).collect::<Vec<_>>(), "ai": ai_note(&c, "item", &url), "ai_ready": crate::ai::active("text").is_some(), "author": author, "accounts_shown": crate::collect::show_accounts(), "all_places": all_places, "where": origin_v["where"],
        "title": title, "url": url, "domain": domain, "via_google_news": domain == "news.google.com",
        "source": source, "platform": platform, "tags": tags.split(", ").filter(|t| !t.is_empty()).collect::<Vec<_>>(),
        "published": published, "fetched": fetched, "delay_s": fetched - published, "age_s": now - published,
        "summary": summary, "chars": summary.chars().count(), "words": words, "title_words": title.split_whitespace().count(), "lang": guess_lang(&text),
        "kept": post.is_some(), "post_id": post.as_ref().map(|p| p.0), "has_embedding": my_emb.is_some(),
        "matched_keywords": matched, "tracked_keywords": terms.len(),
        "region": region, "region_why": region_why,
        "narrative": narrative, "twins": twins,
        "outlet": { "reliability": reliability(&c).get(&source).map(|r| json!({ "score": r.0, "false": r.1, "true": r.2 })), "n24": n24, "n7": n7, "kept7": kept7, "last": last, "prev": prev, "next": next, "feed_ok": feed.as_ref().map(|f| f.1 == 1), "feed_last": feed.as_ref().map(|f| f.0), "feed_error": feed.and_then(|f| f.2) },
        "now": now,
    })))
}

async fn narrative_detail(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let _ = user_of(&app, &h)?;
    let c = app.db.lock().unwrap();
    let n = c
        .query_row("SELECT id,label,status,note,qualified_by,qualified_at,refutation_url FROM narratives WHERE id=?1", params![id], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "label": r.get::<_, String>(1)?, "status": r.get::<_, Option<String>>(2)?, "note": r.get::<_, Option<String>>(3)?,
                       "qualified_by": r.get::<_, Option<String>>(4)?, "qualified_at": r.get::<_, Option<i64>>(5)?, "refutation_url": r.get::<_, Option<String>>(6)? }))
        })
        .optional()
        .ok()
        .flatten()
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "récit introuvable"))?;
    let centre0: Option<Vec<f32>> = c.query_row("SELECT emb FROM narratives WHERE id=?1", params![id], |r| r.get::<_, Option<Vec<u8>>>(0)).ok().flatten().and_then(|b| crate::embed::from_blob(&b));
    let mut st = c.prepare("SELECT title,url,source,platform,region,published,id,emb FROM posts WHERE narrative_id=?1 ORDER BY published DESC LIMIT 100").unwrap();
    let posts: Vec<Value> = st
        .query_map(params![id], |r| {
            let sim = r.get::<_, Option<Vec<u8>>>(7)?.and_then(|b| crate::embed::from_blob(&b)).zip(centre0.as_ref()).map(|(e, c)| (crate::embed::cos(&e, c) * 100.0).round() as i64);
            Ok(json!({ "title": r.get::<_, String>(0)?, "url": r.get::<_, String>(1)?, "source": r.get::<_, String>(2)?,
                       "platform": r.get::<_, String>(3)?, "region": r.get::<_, Option<String>>(4)?, "published": r.get::<_, i64>(5)?, "id": r.get::<_, i64>(6)?, "sim": sim }))
        })
        .unwrap()
        .flatten()
        .collect();
    let now = db::now();
    let mut hourly = vec![0i64; 48];
    let mut st = c.prepare("SELECT (?1-published)/3600, COUNT(*) FROM posts WHERE narrative_id=?2 AND published>=?1-172800 GROUP BY 1").unwrap();
    for (b, n) in st.query_map(params![now, id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).unwrap().flatten() {
        if (0..48).contains(&b) {
            hourly[47 - b as usize] = n;
        }
    }
    let regions: Vec<Value> = {
        let mut st = c.prepare("SELECT region, COUNT(*) FROM posts WHERE narrative_id=?1 AND region IS NOT NULL GROUP BY region ORDER BY 2 DESC").unwrap();
        st.query_map(params![id], |r| Ok(json!({ "region": r.get::<_, String>(0)?, "n": r.get::<_, i64>(1)? }))).unwrap().flatten().collect()
    };
    let label = n["label"].as_str().unwrap_or("").to_string();
    let centre: Option<Vec<f32>> = c.query_row("SELECT emb FROM narratives WHERE id=?1", params![id], |r| r.get::<_, Option<Vec<u8>>>(0)).ok().flatten().and_then(|b| crate::embed::from_blob(&b));
    let suggestions = refutations::suggest(&c, &label, centre.as_deref(), 3);
    let ml = crate::classifier::load(&c).filter(crate::classifier::usable).and_then(|m| crate::classifier::score_narratives(&c, &m, 0).get(&id).copied());
    let log: Vec<Value> = c
        .prepare("SELECT ts,user,action,detail FROM narrative_log WHERE narrative_id=?1 ORDER BY ts DESC, id DESC LIMIT 100")
        .and_then(|mut st| st.query_map(params![id], |r| Ok(json!({ "ts": r.get::<_, i64>(0)?, "user": r.get::<_, String>(1)?, "action": r.get::<_, String>(2)?, "detail": r.get::<_, String>(3)? }))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    let coord = narrative::coordination(&posts.iter().map(|p| (p["source"].as_str().unwrap_or("").to_string(), p["published"].as_i64().unwrap_or(0), p["title"].as_str().unwrap_or("").to_string())).collect::<Vec<_>>());
    Ok(Json(json!({ "narrative": n, "posts": posts, "hourly": hourly, "regions": regions, "suggestions": suggestions, "ml": ml, "log": log, "coordination": coord, "ai": ai_note(&c, "narrative", &id.to_string()) })))
}

#[derive(Deserialize)]
struct Qualify {
    status: Option<String>,
    note: Option<String>,
    refutation_url: Option<String>,
}

const STATUSES: &[&str] = &["vrai", "faux", "trompeur", "a_verifier"];

async fn qualify(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>, Json(b): Json<Qualify>) -> Res {
    let u = need(&app, &h, &["admin", "analyste"])?;
    let status = b.status.filter(|s| !s.is_empty());
    if let Some(s) = &status {
        if !STATUSES.contains(&s.as_str()) {
            return Err(err(StatusCode::BAD_REQUEST, "statut inconnu"));
        }
    }
    let url = b.refutation_url.filter(|s| !s.trim().is_empty());
    if let Some(l) = &url {
        if !(l.starts_with("https://") || l.starts_with("http://")) {
            return Err(err(StatusCode::BAD_REQUEST, "le lien du communiqué doit commencer par http(s)://"));
        }
    }
    let note: String = b.note.unwrap_or_default().chars().take(2000).collect();
    let c = app.db.lock().unwrap();
    let n = c
        .execute(
            "UPDATE narratives SET status=?1, note=?2, refutation_url=?3, qualified_by=?4, qualified_at=?5 WHERE id=?6",
            params![status, note, url, u.name, db::now(), id],
        )
        .unwrap_or(0);
    if n == 0 {
        return Err(err(StatusCode::NOT_FOUND, "récit introuvable"));
    }
    db::audit(&c, &u.name, "qualification", &format!("récit {id} : {}", status.as_deref().unwrap_or("effacé")));
    db::nlog(&c, id, &u.name, "qualification", &format!("{}{}", status.as_deref().unwrap_or("effacée"), if note.is_empty() { String::new() } else { format!(" — {note}") }));
    // Each decision teaches the model: refit now (a few hundred vectors, milliseconds).
    if crate::classifier::retrain(&c).is_some() {
        db::audit(&c, "système", "modèle réentraîné", &format!("après la qualification du récit {id}"));
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct SearchQ {
    q: Option<String>,
    from: Option<String>,
    to: Option<String>,
    platform: Option<String>,
    region: Option<String>,
}

fn day(s: &str, end: bool) -> Option<i64> {
    let d = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
    let t = if end { d.and_hms_opt(23, 59, 59)? } else { d.and_hms_opt(0, 0, 0)? };
    Some(t.and_utc().timestamp())
}

async fn search(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<SearchQ>) -> Res {
    let u = user_of(&app, &h)?;
    let mut sql = String::from("SELECT p.title,p.url,p.source,p.platform,p.region,p.published,p.narrative_id,p.summary FROM posts p WHERE 1=1");
    let mut args: Vec<Sql> = Vec::new();
    if let Some(t) = q.from.as_deref().and_then(|d| day(d, false)) {
        sql += " AND p.published >= ?";
        args.push(Sql::Integer(t));
    }
    if let Some(t) = q.to.as_deref().and_then(|d| day(d, true)) {
        sql += " AND p.published <= ?";
        args.push(Sql::Integer(t));
    }
    for (col, v) in [("platform", &q.platform), ("region", &q.region)] {
        if let Some(v) = v.as_deref().filter(|v| !v.is_empty()) {
            sql += &format!(" AND p.{col} = ?");
            args.push(Sql::Text(v.to_string()));
        }
    }
    // Words are matched without accents or case, all of them must be present ("armee" finds "armée").
    let words: Vec<String> = q.q.as_deref().map(|t| crate::nlp::strip_accents(&t.to_lowercase()).split_whitespace().map(str::to_string).collect()).unwrap_or_default();
    sql += if words.is_empty() { " ORDER BY p.published DESC LIMIT 200" } else { " ORDER BY p.published DESC LIMIT 5000" };
    let c = app.db.lock().unwrap();
    let mut st = c.prepare(&sql).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    let rows: Vec<Value> = st
        .query_map(params_from_iter(args), |r| {
            let hay = crate::nlp::strip_accents(&format!("{} {}", r.get::<_, String>(0)?, r.get::<_, String>(7)?).to_lowercase());
            if !words.iter().all(|w| hay.contains(w.as_str())) {
                return Ok(Value::Null);
            }
            Ok(json!({ "title": r.get::<_, String>(0)?, "url": r.get::<_, String>(1)?, "source": r.get::<_, String>(2)?, "platform": r.get::<_, String>(3)?,
                       "region": r.get::<_, Option<String>>(4)?, "published": r.get::<_, i64>(5)?, "narrative_id": r.get::<_, Option<i64>>(6)? }))
        })
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?
        .flatten()
        .filter(|v| !v.is_null())
        .take(200)
        .collect();
    db::audit(&c, &u.name, "recherche", q.q.as_deref().unwrap_or(""));
    Ok(Json(json!({ "results": rows })))
}

async fn list_keywords(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = need(&app, &h, &["admin", "analyste"])?;
    let c = app.db.lock().unwrap();
    let mut st = c.prepare("SELECT id,term,active FROM keywords ORDER BY term").unwrap();
    let k: Vec<Value> = st.query_map([], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "term": r.get::<_, String>(1)?, "active": r.get::<_, i64>(2)? == 1 }))).unwrap().flatten().collect();
    let mut st = c.prepare("SELECT id,name,kind,url,active FROM sources ORDER BY name").unwrap();
    let s: Vec<Value> = st
        .query_map([], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "url": r.get::<_, String>(3)?, "active": r.get::<_, i64>(4)? == 1 })))
        .unwrap()
        .flatten()
        .collect();
    let (yt, tg) = collect::connectors_enabled();
    Ok(Json(json!({ "keywords": k, "sources": s, "grouping": if crate::embed::get().is_some() { "embeddings" } else { "lexical" }, "connectors": { "youtube": yt, "telegram": tg } })))
}

#[derive(Deserialize)]
struct NewKeyword {
    term: String,
}

async fn add_keyword(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<NewKeyword>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let t = b.term.trim();
    if t.len() < 3 || t.len() > 80 {
        return Err(err(StatusCode::BAD_REQUEST, "mot-clé de 3 à 80 caractères"));
    }
    let c = app.db.lock().unwrap();
    let _ = c.execute("INSERT OR IGNORE INTO keywords(term) VALUES (?1)", params![t]);
    db::audit(&c, &u.name, "mot-clé ajouté", t);
    Ok(Json(json!({ "ok": true })))
}

async fn del_keyword(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let c = app.db.lock().unwrap();
    let _ = c.execute("DELETE FROM keywords WHERE id=?1", params![id]);
    db::audit(&c, &u.name, "mot-clé supprimé", &id.to_string());
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct NewSource {
    name: String,
    url: String,
}

async fn add_source(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<NewSource>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let (name, url) = (b.name.trim(), b.url.trim());
    if name.is_empty() || !(url.starts_with("https://") || url.starts_with("http://") || (url.len() == 24 && url.starts_with("UC"))) {
        return Err(err(StatusCode::BAD_REQUEST, "nom et adresse du flux (http/https) requis"));
    }
    // A YouTube channel (identifier UC… or its /channel/ link) is followed through its public feed, no key needed.
    let channel = url.split(|c: char| c == '/' || c == '=').find(|p| p.len() == 24 && p.starts_with("UC") && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    let (kind, url) = match channel {
        Some(id) if url.contains("youtube.com") || url == id => ("youtube", format!("https://www.youtube.com/feeds/videos.xml?channel_id={id}")),
        _ if url.contains("youtube.com") => return Err(err(StatusCode::BAD_REQUEST, "lien YouTube non reconnu : utilisez l'identifiant de chaîne (UC…) ou youtube.com/channel/UC…")),
        _ => ("rss", url.to_string()),
    };
    let c = app.db.lock().unwrap();
    let _ = c.execute("INSERT OR IGNORE INTO sources(name,kind,url) VALUES (?1,?2,?3)", params![name, kind, url]);
    db::audit(&c, &u.name, "source ajoutée", &url);
    Ok(Json(json!({ "ok": true })))
}

async fn del_source(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let c = app.db.lock().unwrap();
    let _ = c.execute("DELETE FROM sources WHERE id=?1", params![id]);
    db::audit(&c, &u.name, "source supprimée", &id.to_string());
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct NewUser {
    name: String,
    role: String,
    password: Option<String>,
}

fn enrolment(name: &str, secret: &str) -> Value {
    let uri = auth::otpauth_uri(name, secret);
    json!({ "qr": auth::qr_svg(&uri), "secret": secret })
}

async fn list_users(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = need(&app, &h, &["admin"])?;
    let c = app.db.lock().unwrap();
    let mut st = c.prepare("SELECT id,name,role,active FROM users ORDER BY name").unwrap();
    let rows: Vec<Value> = st
        .query_map([], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "role": r.get::<_, String>(2)?, "active": r.get::<_, i64>(3)? == 1 })))
        .unwrap()
        .flatten()
        .collect();
    Ok(Json(json!({ "users": rows })))
}

/// The password and the QR code are returned once, here, and never stored in clear.
async fn create_user(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<NewUser>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let name = b.name.trim();
    if name.len() < 3 || name.len() > 40 || !name.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        return Err(err(StatusCode::BAD_REQUEST, "identifiant de 3 à 40 caractères (lettres, chiffres, . _ -)"));
    }
    if !auth::ROLES.contains(&b.role.as_str()) {
        return Err(err(StatusCode::BAD_REQUEST, "rôle inconnu"));
    }
    let password = b.password.filter(|p| !p.is_empty()).unwrap_or_else(auth::generate_password);
    auth::strong_enough(&password).map_err(|m| err(StatusCode::BAD_REQUEST, m))?;
    let secret = auth::new_totp_secret();
    let hash = auth::hash_password(&password).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    let c = app.db.lock().unwrap();
    c.execute("INSERT INTO users(name,pass,role,totp,created) VALUES (?1,?2,?3,?4,?5)", params![name, hash, b.role, secret, db::now()])
        .map_err(|_| err(StatusCode::CONFLICT, "cet identifiant existe déjà"))?;
    db::audit(&c, &u.name, "compte créé", &format!("{name} ({})", b.role));
    let mut out = enrolment(name, &secret);
    out["password"] = json!(password);
    out["name"] = json!(name);
    Ok(Json(out))
}

async fn reset_2fa(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let secret = auth::new_totp_secret();
    let c = app.db.lock().unwrap();
    let name: String = c
        .query_row("SELECT name FROM users WHERE id=?1", params![id], |r| r.get(0))
        .map_err(|_| err(StatusCode::NOT_FOUND, "compte introuvable"))?;
    let _ = c.execute("UPDATE users SET totp=?1 WHERE id=?2", params![secret, id]);
    let _ = c.execute("DELETE FROM sessions WHERE user_id=?1", params![id]);
    db::audit(&c, &u.name, "double authentification réinitialisée", &name);
    let mut out = enrolment(&name, &secret);
    out["name"] = json!(name);
    Ok(Json(out))
}

#[derive(Deserialize)]
struct Active {
    active: bool,
}

async fn set_active(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>, Json(b): Json<Active>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let c = app.db.lock().unwrap();
    let name: String = c
        .query_row("SELECT name FROM users WHERE id=?1", params![id], |r| r.get(0))
        .map_err(|_| err(StatusCode::NOT_FOUND, "compte introuvable"))?;
    if name == u.name && !b.active {
        return Err(err(StatusCode::BAD_REQUEST, "vous ne pouvez pas désactiver votre propre compte"));
    }
    let _ = c.execute("UPDATE users SET active=?1 WHERE id=?2", params![b.active as i64, id]);
    if !b.active {
        let _ = c.execute("DELETE FROM sessions WHERE user_id=?1", params![id]);
    }
    db::audit(&c, &u.name, if b.active { "compte réactivé" } else { "compte désactivé" }, &name);
    Ok(Json(json!({ "ok": true })))
}

async fn alerts_state(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = need(&app, &h, &["admin"])?;
    let ch = alerts::channels();
    let c = app.db.lock().unwrap();
    let mut st = c.prepare("SELECT id,kind,address,min_level,active,daily FROM recipients ORDER BY kind,address").unwrap();
    let list: Vec<Value> = st
        .query_map([], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "address": alerts::mask(&r.get::<_, String>(2)?),
                       "min_level": r.get::<_, String>(3)?, "active": r.get::<_, i64>(4)? == 1, "daily": r.get::<_, i64>(5)? == 1 }))
        })
        .unwrap()
        .flatten()
        .collect();
    let mut st = c.prepare("SELECT a.ts,a.rank,n.label FROM alert_log a JOIN narratives n ON n.id=a.narrative_id ORDER BY a.id DESC LIMIT 20").unwrap();
    let recent: Vec<Value> = st.query_map([], |r| Ok(json!({ "ts": r.get::<_, i64>(0)?, "rank": r.get::<_, i64>(1)?, "label": r.get::<_, String>(2)? }))).unwrap().flatten().collect();
    Ok(Json(json!({ "recipients": list, "recent": recent, "smtp": ch.smtp.is_some(), "sms": ch.sms.is_some(), "telegram": ch.telegram.is_some(), "whatsapp": ch.whatsapp.is_some(), "levels": alerts::LEVELS })))
}

#[derive(Deserialize)]
struct NewRecipient {
    kind: String,
    address: String,
    min_level: String,
}

async fn add_recipient(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<NewRecipient>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let addr = b.address.split_whitespace().collect::<String>();
    match b.kind.as_str() {
        "email" if alerts::valid_email(&addr) => {}
        "email" => return Err(err(StatusCode::BAD_REQUEST, "adresse e-mail invalide")),
        "sms" if alerts::valid_phone(&addr) => {}
        "sms" => return Err(err(StatusCode::BAD_REQUEST, "numéro au format international : +237612345678")),
        "whatsapp" if alerts::valid_phone(&addr) => {}
        "whatsapp" => return Err(err(StatusCode::BAD_REQUEST, "numéro WhatsApp au format international : +237612345678")),
        "telegram" if alerts::valid_chat(&addr) => {}
        "telegram" => return Err(err(StatusCode::BAD_REQUEST, "identifiant de conversation Telegram : un nombre (ex. -1001234567890) ou @nomducanal")),
        _ => return Err(err(StatusCode::BAD_REQUEST, "type inconnu")),
    }
    if !alerts::LEVELS.contains(&b.min_level.as_str()) {
        return Err(err(StatusCode::BAD_REQUEST, "niveau inconnu"));
    }
    let c = app.db.lock().unwrap();
    c.execute("INSERT INTO recipients(kind,address,min_level) VALUES (?1,?2,?3)", params![b.kind, addr, b.min_level])
        .map_err(|_| err(StatusCode::CONFLICT, "destinataire déjà enregistré"))?;
    db::audit(&c, &u.name, "destinataire d'alerte ajouté", &format!("{} {}", b.kind, alerts::mask(&addr)));
    Ok(Json(json!({ "ok": true })))
}

async fn set_daily(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>, Json(b): Json<Active>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let c = app.db.lock().unwrap();
    let n = c.execute("UPDATE recipients SET daily=?1 WHERE id=?2 AND kind='email'", params![b.active as i64, id]).unwrap_or(0);
    if n == 0 {
        return Err(err(StatusCode::BAD_REQUEST, "le rapport quotidien se reçoit par e-mail uniquement"));
    }
    db::audit(&c, &u.name, "rapport quotidien", &format!("destinataire {id} : {}", if b.active { "activé" } else { "désactivé" }));
    Ok(Json(json!({ "ok": true })))
}

async fn del_recipient(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let c = app.db.lock().unwrap();
    let _ = c.execute("DELETE FROM recipients WHERE id=?1", params![id]);
    db::audit(&c, &u.name, "destinataire d'alerte supprimé", &id.to_string());
    Ok(Json(json!({ "ok": true })))
}

/// Sends a harmless test message to one recipient, to check the channel before a real alert.
async fn test_recipient(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let (kind, addr): (String, String) = {
        let c = app.db.lock().unwrap();
        c.query_row("SELECT kind,address FROM recipients WHERE id=?1", params![id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| err(StatusCode::NOT_FOUND, "destinataire introuvable"))?
    };
    let ch = alerts::channels();
    let res = alerts::deliver(&ch, &app.http, &kind, &addr, "[ARGUS] Message de test", "Message de test : la chaîne d'alerte fonctionne.", "ARGUS: message de test, la chaine d'alerte fonctionne.").await;
    {
        let c = app.db.lock().unwrap();
        db::audit(&c, &u.name, "test d'alerte", &format!("{kind} {} : {}", alerts::mask(&addr), if res.is_ok() { "ok" } else { "échec" }));
    }
    match res {
        Ok(()) => Ok(Json(json!({ "ok": true }))),
        Err(e) => Err(err(StatusCode::BAD_GATEWAY, &e)),
    }
}

#[derive(Deserialize)]
struct RefQuery {
    q: Option<String>,
}

async fn list_refutations(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<RefQuery>) -> Res {
    let _ = user_of(&app, &h)?;
    let c = app.db.lock().unwrap();
    let like = format!("%{}%", q.q.unwrap_or_default().trim().replace('%', "").replace('_', ""));
    let mut st = c
        .prepare("SELECT id,title,body,url,narrative_id,created_by,created,validated_by,validated_at FROM refutations WHERE title LIKE ?1 OR body LIKE ?1 ORDER BY created DESC LIMIT 200")
        .unwrap();
    let rows: Vec<Value> = st
        .query_map(params![like], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "body": r.get::<_, String>(2)?, "url": r.get::<_, Option<String>>(3)?,
                       "narrative_id": r.get::<_, Option<i64>>(4)?, "by": r.get::<_, String>(5)?, "created": r.get::<_, i64>(6)?, "validated_by": r.get::<_, Option<String>>(7)?, "validated_at": r.get::<_, Option<i64>>(8)? }))
        })
        .unwrap()
        .flatten()
        .collect();
    Ok(Json(json!({ "refutations": rows })))
}

#[derive(Deserialize)]
struct NewRef {
    title: String,
    body: Option<String>,
    url: Option<String>,
    narrative_id: Option<i64>,
}

async fn add_refutation(State(app): State<Ctx>, h: HeaderMap, Json(b): Json<NewRef>) -> Res {
    let u = need(&app, &h, &["admin", "analyste"])?;
    let title = b.title.trim();
    let body = b.body.unwrap_or_default();
    if title.chars().count() < 5 || title.chars().count() > 200 || body.chars().count() > 5000 {
        return Err(err(StatusCode::BAD_REQUEST, "titre de 5 à 200 caractères, texte de 5000 au plus"));
    }
    let url = b.url.map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if url.as_deref().is_some_and(|x| !(x.starts_with("http://") || x.starts_with("https://"))) {
        return Err(err(StatusCode::BAD_REQUEST, "le lien doit commencer par http:// ou https://"));
    }
    let vector: Option<Vec<u8>> = match crate::embed::get() {
        Some(e) => {
            let text = crate::embed::post_text(title, &body);
            tokio::task::spawn_blocking(move || e.embed(&[text]).ok().and_then(|mut v| v.pop()).map(|v| crate::embed::to_blob(&v))).await.ok().flatten()
        }
        None => None,
    };
    let c = app.db.lock().unwrap();
    c.execute("INSERT INTO refutations(title,body,url,narrative_id,created_by,created,emb) VALUES (?1,?2,?3,?4,?5,?6,?7)", params![title, body, url, b.narrative_id, u.name, db::now(), vector])
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "enregistrement impossible"))?;
    let id = c.last_insert_rowid();
    db::audit(&c, &u.name, "démenti ajouté", &format!("{id} : {title}"));
    if let Some(n) = b.narrative_id {
        db::nlog(&c, n, &u.name, "démenti proposé", title);
    }
    Ok(Json(json!({ "id": id, "pending": true })))
}

/// Two-person rule: a refutation only counts (suggested on narratives, taught to the model) once a second
/// person, never its author, has validated it.
async fn validate_refutation(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let u = need(&app, &h, &["admin", "analyste"])?;
    let c = app.db.lock().unwrap();
    let (by, done, nid, title): (String, Option<String>, Option<i64>, String) = c
        .query_row("SELECT created_by,validated_by,narrative_id,title FROM refutations WHERE id=?1", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(|_| err(StatusCode::NOT_FOUND, "démenti introuvable"))?;
    if done.is_some() {
        return Err(err(StatusCode::CONFLICT, "déjà validé"));
    }
    if by.eq_ignore_ascii_case(&u.name) {
        return Err(err(StatusCode::FORBIDDEN, "un démenti doit être validé par une autre personne que son auteur"));
    }
    let _ = c.execute("UPDATE refutations SET validated_by=?1, validated_at=?2 WHERE id=?3", params![u.name, db::now(), id]);
    db::audit(&c, &u.name, "démenti validé", &format!("{id} (auteur : {by})"));
    if let Some(n) = nid {
        db::nlog(&c, n, &u.name, "démenti validé", &title);
    }
    crate::classifier::retrain(&c);
    Ok(Json(json!({ "ok": true })))
}

async fn del_refutation(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let u = need(&app, &h, &["admin"])?;
    let c = app.db.lock().unwrap();
    let _ = c.execute("DELETE FROM refutations WHERE id=?1", params![id]);
    db::audit(&c, &u.name, "démenti supprimé", &id.to_string());
    Ok(Json(json!({ "ok": true })))
}

fn pdf_response(name: &str, bytes: Vec<u8>) -> Response {
    let mut r = bytes.into_response();
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        r.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    r
}

#[derive(Deserialize)]
struct RepQuery {
    days: Option<i64>,
}

/// Report computed now, over the last `days` days (7 by default).
async fn report_now(State(app): State<Ctx>, h: HeaderMap, Query(q): Query<RepQuery>) -> Result<Response, (StatusCode, Json<Value>)> {
    let u = need(&app, &h, &["admin", "analyste", "lecteur"])?;
    let days = q.days.unwrap_or(7).clamp(1, 31);
    let c = app.db.lock().unwrap();
    let bytes = report::build(&c, days);
    db::audit(&c, &u.name, "rapport généré", &format!("{days} jours"));
    Ok(pdf_response(&report::file_name(db::now()), bytes))
}

async fn reports_list(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = user_of(&app, &h)?;
    let mut names: Vec<String> = std::fs::read_dir(&app.report_dir)
        .map(|d| d.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with("argus-rapport-") && n.ends_with(".pdf")).collect())
        .unwrap_or_default();
    names.sort();
    names.reverse();
    Ok(Json(json!({ "reports": names })))
}

async fn report_file(State(app): State<Ctx>, h: HeaderMap, Path(name): Path<String>) -> Result<Response, (StatusCode, Json<Value>)> {
    let u = user_of(&app, &h)?;
    // Only names of the exact generated form: no path separators, no traversal.
    let ok = name.len() == 26 && name.starts_with("argus-rapport-") && name.ends_with(".pdf") && name[14..22].chars().all(|c| c.is_ascii_digit());
    if !ok {
        return Err(err(StatusCode::NOT_FOUND, "rapport introuvable"));
    }
    let bytes = std::fs::read(app.report_dir.join(&name)).map_err(|_| err(StatusCode::NOT_FOUND, "rapport introuvable"))?;
    db::audit(&app.db.lock().unwrap(), &u.name, "rapport téléchargé", &name);
    Ok(pdf_response(&name, bytes))
}

/// The analyst disagrees with the grouping: the post leaves its narrative and starts its own.
/// It stays there: grouping only ever places posts that have no narrative yet.
async fn detach_post(State(app): State<Ctx>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let u = need(&app, &h, &["admin", "analyste"])?;
    let c = app.db.lock().unwrap();
    let (title, summary, published, from, emb): (String, String, i64, Option<i64>, Option<Vec<u8>>) = c
        .query_row("SELECT title,summary,published,narrative_id,emb FROM posts WHERE id=?1", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .map_err(|_| err(StatusCode::NOT_FOUND, "publication introuvable"))?;
    let Some(from) = from else { return Err(err(StatusCode::BAD_REQUEST, "cette publication n'appartient à aucun récit")) };
    let n_posts: i64 = c.query_row("SELECT COUNT(*) FROM posts WHERE narrative_id=?1", params![from], |r| r.get(0)).unwrap_or(0);
    if n_posts < 2 {
        return Err(err(StatusCode::BAD_REQUEST, "c'est la seule publication de ce récit"));
    }
    let vec = serde_json::to_string(&crate::nlp::vector(&title, &summary, &Default::default())).unwrap_or_else(|_| "{}".into());
    c.execute("INSERT INTO narratives(label,vec,emb,emb_n,created,updated) VALUES (?1,?2,?3,?4,?5,?5)", params![title, vec, emb, emb.is_some() as i64, published])
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "détachement impossible"))?;
    let nid = c.last_insert_rowid();
    let _ = c.execute("UPDATE posts SET narrative_id=?1 WHERE id=?2", params![nid, id]);
    db::nlog(&c, from, &u.name, "publication détachée", &title);
    db::nlog(&c, nid, &u.name, "récit créé par détachement", &title);
    // The centre of the narrative it left is recomputed from the posts that stay.
    let rest: Vec<Vec<f32>> = c
        .prepare("SELECT emb FROM posts WHERE narrative_id=?1 AND emb IS NOT NULL")
        .and_then(|mut st| st.query_map(params![from], |r| r.get::<_, Vec<u8>>(0)).map(|r| r.flatten().filter_map(|b| crate::embed::from_blob(&b)).collect()))
        .unwrap_or_default();
    if let Some(first) = rest.first() {
        let mut centre = first.clone();
        for (i, v) in rest.iter().enumerate().skip(1) {
            centre = crate::embed::fold(&centre, i as i64, v);
        }
        let _ = c.execute("UPDATE narratives SET emb=?1, emb_n=?2 WHERE id=?3", params![crate::embed::to_blob(&centre), rest.len() as i64, from]);
    }
    db::audit(&c, &u.name, "publication détachée", &format!("publication {id} : récit {from} → {nid}"));
    Ok(Json(json!({ "narrative_id": nid })))
}

async fn audit_log(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let _ = need(&app, &h, &["admin"])?;
    let c = app.db.lock().unwrap();
    let mut st = c.prepare("SELECT ts,user,action,detail FROM audit ORDER BY id DESC LIMIT 300").unwrap();
    let rows: Vec<Value> = st
        .query_map([], |r| Ok(json!({ "ts": r.get::<_, i64>(0)?, "user": r.get::<_, String>(1)?, "action": r.get::<_, String>(2)?, "detail": r.get::<_, String>(3)? })))
        .unwrap()
        .flatten()
        .collect();
    Ok(Json(json!({ "entries": rows })))
}

async fn collect_now(State(app): State<Ctx>, h: HeaderMap) -> Res {
    let u = need(&app, &h, &["admin"])?;
    {
        let c = app.db.lock().unwrap();
        db::audit(&c, &u.name, "collecte manuelle", "");
    }
    let rep = collect::run_cycle(&app.db, &app.http).await;
    Ok(Json(json!({ "fetched": rep.fetched, "added": rep.added, "filtered": rep.filtered, "grouped": rep.grouped, "alerts": rep.alerts, "errors": rep.errors })))
}

const FONTS: &[(&str, &[u8])] = &[
    ("chakra-petch-600.woff2", include_bytes!("../ui/fonts/chakra-petch-600.woff2")),
    ("chakra-petch-700.woff2", include_bytes!("../ui/fonts/chakra-petch-700.woff2")),
    ("inter-400.woff2", include_bytes!("../ui/fonts/inter-400.woff2")),
    ("inter-600.woff2", include_bytes!("../ui/fonts/inter-600.woff2")),
    ("jetbrains-mono-400.woff2", include_bytes!("../ui/fonts/jetbrains-mono-400.woff2")),
    ("jetbrains-mono-600.woff2", include_bytes!("../ui/fonts/jetbrains-mono-600.woff2")),
    ("jetbrains-mono-700.woff2", include_bytes!("../ui/fonts/jetbrains-mono-700.woff2")),
];

async fn font(Path(name): Path<String>) -> Response {
    match FONTS.iter().find(|(n, _)| *n == name) {
        Some((_, bytes)) => ([(header::CONTENT_TYPE, "font/woff2"), (header::CACHE_CONTROL, "public, max-age=604800, immutable")], *bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn asset(body: &'static str, mime: &'static str) -> Response {
    ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

async fn secure(mut resp: Response) -> Response {
    let h = resp.headers_mut();
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    h.insert("content-security-policy", HeaderValue::from_static("default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'"));
    resp
}

pub fn router(app: Ctx) -> Router {
    Router::new()
        .route("/", get(|| async { asset(include_str!("../ui/index.html"), "text/html; charset=utf-8") }))
        .route("/map.js", get(|| async { asset(include_str!("../ui/map.js"), "text/javascript; charset=utf-8") }))
        .route("/fonts/:name", get(font))
        .route("/app.js", get(|| async { asset(include_str!("../ui/app.js"), "text/javascript; charset=utf-8") }))
        .route("/style.css", get(|| async { asset(include_str!("../ui/style.css"), "text/css; charset=utf-8") }))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/mode", get(|State(app): State<Ctx>| async move { Json(json!({ "two_factor": !app.no_2fa })) }))
        .route("/api/me", get(me))
        .route("/api/overview", get(overview))
        .route("/api/narrative/:id", get(narrative_detail))
        .route("/api/narrative/:id/qualify", post(qualify))
        .route("/api/search", get(search))
        .route("/api/config", get(list_keywords))
        .route("/api/keywords", post(add_keyword))
        .route("/api/keywords/:id", delete(del_keyword))
        .route("/api/sources", post(add_source))
        .route("/api/sources/:id", delete(del_source))
        .route("/api/audit", get(audit_log))
        .route("/api/timeline", get(timeline))
        .route("/api/feed", get(feed))
        .route("/api/item", get(item_detail))
        .route("/api/media", get(media))
        .route("/api/region", get(region_detail))
        .route("/api/outlets", post(set_outlet))
        .route("/api/facets", get(facets))
        .route("/api/pulse", get(pulse))
        .route("/api/system", get(system))
        .route("/api/audit/verify", get(audit_verify))
        .route("/api/backups", get(backups_get).post(backups_make))
        .route("/api/backups/:name", get(backup_download))
        .route("/api/img", get(img))
        .route("/api/abroad", get(abroad))
        .route("/api/ai/image", post(ai_image))
        .route("/api/ingest", post(ingest))
        .route("/api/settings", get(settings_get).put(settings_put))
        .route("/api/settings/test", post(settings_test))
        .route("/api/ai/providers", get(ai_providers_get).put(ai_providers_put))
        .route("/api/ai/test", post(ai_test))
        .route("/api/ai/models", post(ai_models))
        .route("/api/ai/narrative", post(ai_narrative))
        .route("/api/ai/item", post(ai_item))
        .route("/api/classifier", get(classifier_status))
        .route("/api/classifier/train", post(classifier_train))
        .route("/api/post/:id/detach", post(detach_post))
        .route("/api/refutations", get(list_refutations).post(add_refutation))
        .route("/api/refutations/:id", delete(del_refutation))
        .route("/api/refutations/:id/validate", post(validate_refutation))
        .route("/api/report.pdf", get(report_now))
        .route("/api/reports", get(reports_list))
        .route("/api/reports/:name", get(report_file))
        .route("/api/alerts", get(alerts_state))
        .route("/api/recipients", post(add_recipient))
        .route("/api/recipients/:id", delete(del_recipient))
        .route("/api/recipients/:id/daily", post(set_daily))
        .route("/api/recipients/:id/test", post(test_recipient))
        .route("/api/users", get(list_users).post(create_user))
        .route("/api/users/:id/reset2fa", post(reset_2fa))
        .route("/api/users/:id/active", post(set_active))
        .route("/healthz", get(|| async { "ok" }))
        .route("/api/collect", post(collect_now))
        .layer(axum::middleware::map_response(secure))
        .with_state(app)
}

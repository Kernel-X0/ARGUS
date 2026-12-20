use rusqlite::{params, Connection};

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn open(path: &str) -> anyhow::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
         CREATE TABLE IF NOT EXISTS users(
            id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, pass TEXT NOT NULL, role TEXT NOT NULL,
            totp TEXT NOT NULL, active INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS sessions(
            token_hash TEXT PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id), expires INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS keywords(id INTEGER PRIMARY KEY, term TEXT UNIQUE NOT NULL, active INTEGER NOT NULL DEFAULT 1);
         CREATE TABLE IF NOT EXISTS sources(
            id INTEGER PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, url TEXT UNIQUE NOT NULL, active INTEGER NOT NULL DEFAULT 1);
         CREATE TABLE IF NOT EXISTS narratives(
            id INTEGER PRIMARY KEY, label TEXT NOT NULL, vec TEXT NOT NULL, created INTEGER NOT NULL, updated INTEGER NOT NULL,
            status TEXT, note TEXT, qualified_by TEXT, qualified_at INTEGER, refutation_url TEXT);
         CREATE TABLE IF NOT EXISTS posts(
            id INTEGER PRIMARY KEY, url TEXT UNIQUE NOT NULL, title TEXT NOT NULL, summary TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL, platform TEXT NOT NULL, region TEXT, published INTEGER NOT NULL, fetched INTEGER NOT NULL,
            narrative_id INTEGER REFERENCES narratives(id));
         CREATE INDEX IF NOT EXISTS posts_pub ON posts(published);
         CREATE INDEX IF NOT EXISTS posts_nar ON posts(narrative_id);
         CREATE TABLE IF NOT EXISTS recipients(
            id INTEGER PRIMARY KEY, kind TEXT NOT NULL, address TEXT NOT NULL, min_level TEXT NOT NULL DEFAULT 'élevé',
            active INTEGER NOT NULL DEFAULT 1, UNIQUE(kind,address));
         CREATE TABLE IF NOT EXISTS alert_log(id INTEGER PRIMARY KEY, narrative_id INTEGER NOT NULL, rank INTEGER NOT NULL, ts INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS alert_log_n ON alert_log(narrative_id);
         CREATE TABLE IF NOT EXISTS refutations(
            id INTEGER PRIMARY KEY, title TEXT NOT NULL, body TEXT NOT NULL DEFAULT '', url TEXT, narrative_id INTEGER,
            created_by TEXT NOT NULL, created INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS wire(
            url TEXT PRIMARY KEY, title TEXT NOT NULL, source TEXT NOT NULL, platform TEXT NOT NULL, region TEXT, published INTEGER NOT NULL, fetched INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS wire_pub ON wire(published);
         CREATE TABLE IF NOT EXISTS narrative_log(id INTEGER PRIMARY KEY, narrative_id INTEGER NOT NULL, ts INTEGER NOT NULL, user TEXT NOT NULL, action TEXT NOT NULL, detail TEXT NOT NULL DEFAULT '');
         CREATE INDEX IF NOT EXISTS narrative_log_n ON narrative_log(narrative_id);
         CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL, secret INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS images(url TEXT PRIMARY KEY, phash INTEGER, ts INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS ai_notes(kind TEXT NOT NULL, ref TEXT NOT NULL, text TEXT NOT NULL, ts INTEGER NOT NULL, provider TEXT NOT NULL, PRIMARY KEY(kind,ref));
         CREATE TABLE IF NOT EXISTS outlets(
            name TEXT PRIMARY KEY, country TEXT NOT NULL DEFAULT '', city TEXT NOT NULL DEFAULT '', region TEXT, note TEXT NOT NULL DEFAULT '');
         CREATE TABLE IF NOT EXISTS feed_status(
            label TEXT PRIMARY KEY, platform TEXT NOT NULL, last_fetch INTEGER NOT NULL, ok INTEGER NOT NULL, items INTEGER NOT NULL DEFAULT 0, kept INTEGER NOT NULL DEFAULT 0, error TEXT);
         CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS audit(id INTEGER PRIMARY KEY, ts INTEGER NOT NULL, user TEXT NOT NULL, action TEXT NOT NULL, detail TEXT NOT NULL);",
    )?;
    // Columns added after the first release: embeddings of posts, narratives (centre) and refutations.
    for (t, c, ty) in [("posts", "emb", "BLOB"), ("narratives", "emb", "BLOB"), ("narratives", "emb_n", "INTEGER NOT NULL DEFAULT 0"), ("refutations", "emb", "BLOB"), ("wire", "summary", "TEXT NOT NULL DEFAULT ''"), ("wire", "tags", "TEXT NOT NULL DEFAULT ''"), ("wire", "places", "TEXT NOT NULL DEFAULT ''"), ("wire", "author", "TEXT NOT NULL DEFAULT ''"), ("feed_status", "fails", "INTEGER NOT NULL DEFAULT 0"), ("feed_status", "last_ok", "INTEGER"), ("refutations", "validated_by", "TEXT"), ("refutations", "validated_at", "INTEGER"), ("recipients", "daily", "INTEGER NOT NULL DEFAULT 0"), ("wire", "scope", "TEXT NOT NULL DEFAULT 'local'"), ("wire", "countries", "TEXT NOT NULL DEFAULT ''"), ("wire", "themes", "TEXT NOT NULL DEFAULT ''"), ("wire", "image", "TEXT NOT NULL DEFAULT ''"), ("sources", "scope", "TEXT NOT NULL DEFAULT 'local'"), ("audit", "hash", "TEXT NOT NULL DEFAULT ''"), ("wire", "image_tried", "INTEGER NOT NULL DEFAULT 0"), ("wire", "themes_sem", "INTEGER NOT NULL DEFAULT 0")] {
        let has: bool = conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{t}') WHERE name='{c}'"))?.exists([])?;
        if !has {
            conn.execute(&format!("ALTER TABLE {t} ADD COLUMN {c} {ty}"), [])?;
        }
    }
    seed(&conn)?;
    crate::ops::backfill(&conn);
    crate::settings::init(path, &conn);
    crate::images::init(path);
    Ok(conn)
}

/// Direct feeds of Cameroonian news sites, checked to answer with valid RSS. Added once; the administrator
/// can deactivate or delete any of them and it will not come back.
pub const MEDIA_FEEDS: &[(&str, &str)] = &[
    ("Actu Cameroun", "https://actucameroun.com/feed/"),
    ("Journal du Cameroun", "https://www.journalducameroun.com/feed/"),
    ("Data Cameroon", "https://datacameroon.com/feed/"),
    ("Cameroon News Agency", "https://cameroonnewsagency.com/feed/"),
    ("Mimi Mefo Info", "https://mimimefoinfos.com/feed/"),
    ("237online", "https://www.237online.com/feed/"),
    ("Cameroon Concord News", "https://cameroonconcordnews.com/feed/"),
    ("Investir au Cameroun", "https://www.investiraucameroun.com/feed"),
    ("Cameroon Intelligence Report", "https://cameroonintelligencereport.com/feed/"),
];

/// First-run keywords, taken from the specification's examples; the administrator edits them.
fn seed(conn: &Connection) -> anyhow::Result<()> {
    // Headquarters of outlets whose location is public and certain; the administrator completes the rest.
    if meta_get(conn, "seed_outlets_v1").is_none() {
        for (n, country, city, region) in [
            ("Cameroon-Tribune", "Cameroun", "Yaoundé", Some("Centre")), ("Journal du Cameroun", "Cameroun", "Douala", Some("Littoral")),
            ("Investir au Cameroun", "Cameroun", "Douala", Some("Littoral")), ("Camer.be", "Belgique", "Bruxelles", None),
            ("RFI", "France", "Paris", None), ("Jeune Afrique", "France", "Paris", None), ("Africa Intelligence", "France", "Paris", None),
            ("Afrik", "France", "Paris", None), ("Le360 Afrique", "Maroc", "Casablanca", None),
            ("Actu Cameroun", "Cameroun", "", None), ("Data Cameroon", "Cameroun", "", None), ("Cameroon News Agency", "Cameroun", "", None), ("Mimi Mefo Info", "Cameroun", "", None),
            ("237online", "Cameroun", "", None), ("Cameroon Concord News", "Cameroun", "", None), ("Cameroon Intelligence Report", "Cameroun", "", None), ("Cameroun24", "Cameroun", "", None),
        ] {
            conn.execute("INSERT OR IGNORE INTO outlets(name,country,city,region) VALUES (?1,?2,?3,?4)", params![n, country, city, region])?;
        }
        meta_set(conn, "seed_outlets_v1", "1");
    }
    // The gazetteer grew: every stored article gets its places and region again, once.
    if meta_get(conn, "places_v2").is_none() {
        let rows: Vec<(String, String, String)> = conn
            .prepare("SELECT url,title,summary FROM wire")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .flatten()
            .collect();
        for (url, t, su) in rows {
            let pl = crate::nlp::places(&format!("{t} {su}"));
            let names = pl.iter().filter(|p| !p.is_region).map(|p| p.name).collect::<Vec<_>>().join(", ");
            conn.execute("UPDATE wire SET region=?1, places=?2 WHERE url=?3", params![pl.first().map(|p| p.region), names, url])?;
            conn.execute("UPDATE posts SET region=?1 WHERE url=?2", params![pl.first().map(|p| p.region), url])?;
        }
        meta_set(conn, "places_v2", "1");
    }
    // Foreign media: what others say about Cameroon. Feeds are read whole but only articles that name Cameroon are kept.
    if meta_get(conn, "seed_foreign_v1").is_none() {
        for (name, url, kind) in [
            ("BBC Afrique", "https://feeds.bbci.co.uk/news/world/africa/rss.xml", "rss"),
            ("RFI Afrique", "https://www.rfi.fr/fr/afrique/rss", "rss"),
            ("France 24 Afrique", "https://www.france24.com/fr/afrique/rss", "rss"),
            ("Jeune Afrique", "https://www.jeuneafrique.com/feed/", "rss"),
            ("The Africa Report", "https://www.theafricareport.com/feed/", "rss"),
            ("Al Jazeera", "https://www.aljazeera.com/xml/rss/all.xml", "rss"),
            ("Presse étrangère (EN) « Cameroon military »", "https://news.google.com/rss/search?q=Cameroon%20military%20when:3d&hl=en-US&gl=US&ceid=US:en", "gnews"),
            ("Presse étrangère (EN) « Cameroon army »", "https://news.google.com/rss/search?q=Cameroon%20army%20when:3d&hl=en-GB&gl=GB&ceid=GB:en", "gnews"),
            ("Presse étrangère (EN) « Cameroon Boko Haram »", "https://news.google.com/rss/search?q=Cameroon%20Boko%20Haram%20when:3d&hl=en-US&gl=US&ceid=US:en", "gnews"),
            ("Presse étrangère (EN) « Cameroon Anglophone crisis »", "https://news.google.com/rss/search?q=Cameroon%20Anglophone%20crisis%20when:3d&hl=en-US&gl=US&ceid=US:en", "gnews"),
            ("Presse étrangère (FR) « Cameroun armée »", "https://news.google.com/rss/search?q=Cameroun%20arm%C3%A9e%20when:3d&hl=fr&gl=BE&ceid=BE:fr", "gnews"),
            ("Presse étrangère (FR) « Cameroun défense »", "https://news.google.com/rss/search?q=Cameroun%20d%C3%A9fense%20when:3d&hl=fr&gl=CH&ceid=CH:fr", "gnews"),
        ] {
            conn.execute("INSERT OR IGNORE INTO sources(name,url,kind,scope) VALUES (?1,?2,?3,'foreign')", params![name, url, kind])?;
        }
        for (n, c, ci) in [("BBC Afrique", "Royaume-Uni", "Londres"), ("RFI Afrique", "France", "Paris"), ("France 24 Afrique", "France", "Paris"), ("Jeune Afrique", "France", "Paris"), ("The Africa Report", "France", "Paris"), ("Al Jazeera", "Qatar", "Doha")] {
            conn.execute("INSERT OR IGNORE INTO outlets(name,country,city) VALUES (?1,?2,?3)", params![n, c, ci])?;
        }
        meta_set(conn, "seed_foreign_v1", "1");
    }
    // Countries and themes of the articles already on the wire.
    if meta_get(conn, "enrich_v1").is_none() {
        let rows: Vec<(String, String, String)> = conn.prepare("SELECT url,title,summary FROM wire")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.flatten().collect();
        for (url, t, su) in rows {
            let text = format!("{t} {su}");
            conn.execute("UPDATE wire SET countries=?1, themes=?2 WHERE url=?3", params![crate::nlp::countries(&text).join(", "), crate::nlp::themes(&text).join(", "), url])?;
        }
        meta_set(conn, "enrich_v1", "1");
    }
    // Outlets with no usable feed or whose site refuses automated clients: followed through the public
    // Google News index of their domain (titles, summaries and dates only, no page scraping).
    if meta_get(conn, "seed_media_v2").is_none() {
        for (name, domain) in [("Cameroon-Tribune", "cameroon-tribune.cm"), ("CRTV", "crtv.cm"), ("Camer.be", "camer.be"), ("CamerounWeb", "camerounweb.com"), ("Cameroun24", "cameroun24.net")] {
            let url = format!("https://news.google.com/rss/search?q=site:{domain}%20when:3d&hl=fr&gl=FR&ceid=FR:fr");
            conn.execute("INSERT OR IGNORE INTO sources(name,url,kind) VALUES (?1,?2,'rss')", params![name, url])?;
        }
        meta_set(conn, "seed_media_v2", "1");
    }
    if meta_get(conn, "seed_media_v1").is_none() {
        for (name, url) in MEDIA_FEEDS {
            conn.execute("INSERT OR IGNORE INTO sources(name,kind,url) VALUES (?1,'rss',?2)", params![name, url])?;
        }
        // The wire starts with what is already stored, so the live page is never empty after an upgrade.
        conn.execute("INSERT OR IGNORE INTO wire(url,title,source,platform,region,published,fetched,summary) SELECT url,title,source,platform,region,published,fetched,summary FROM posts", [])?;
        meta_set(conn, "seed_media_v1", "1");
    }
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM keywords", [], |r| r.get(0))?;
    if n == 0 {
        for t in ["armée camerounaise", "BIR Cameroun", "Mindef Cameroun", "forces de défense Cameroun"] {
            conn.execute("INSERT OR IGNORE INTO keywords(term) VALUES (?1)", params![t])?;
        }
    }
    Ok(())
}

pub fn audit(conn: &Connection, user: &str, action: &str, detail: &str) {
    let prev: String = conn.query_row("SELECT hash FROM audit ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap_or_default();
    let ts = now();
    let _ = conn.execute("INSERT INTO audit(ts,user,action,detail,hash) VALUES (?1,?2,?3,?4,?5)", params![ts, user, action, detail, crate::ops::chain_hash(&prev, ts, user, action, detail)]);
}

/// Contents are raw for 12 months, qualified narratives are kept (specification, section 7).
pub fn purge_old(conn: &Connection) -> anyhow::Result<usize> {
    let _ = conn.execute("DELETE FROM wire WHERE published < ?1", params![now() - 14 * 86_400]);
    let cutoff = now() - 365 * 86_400;
    let n = conn.execute(
        "DELETE FROM posts WHERE published < ?1 AND (narrative_id IS NULL OR narrative_id NOT IN (SELECT id FROM narratives WHERE status IS NOT NULL))",
        params![cutoff],
    )?;
    Ok(n)
}

/// One line in the action history of a narrative: who did what, when.
pub fn nlog(conn: &Connection, narrative_id: i64, user: &str, action: &str, detail: &str) {
    let _ = conn.execute("INSERT INTO narrative_log(narrative_id,ts,user,action,detail) VALUES (?1,?2,?3,?4,?5)", params![narrative_id, now(), user, action, detail]);
}

pub fn meta_get(conn: &Connection, k: &str) -> Option<String> {
    conn.query_row("SELECT v FROM meta WHERE k=?1", params![k], |r| r.get(0)).ok()
}

pub fn meta_set(conn: &Connection, k: &str, v: &str) {
    let _ = conn.execute("INSERT INTO meta(k,v) VALUES (?1,?2) ON CONFLICT(k) DO UPDATE SET v=excluded.v", params![k, v]);
}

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
         CREATE TABLE IF NOT EXISTS feed_status(
            label TEXT PRIMARY KEY, platform TEXT NOT NULL, last_fetch INTEGER NOT NULL, ok INTEGER NOT NULL, items INTEGER NOT NULL DEFAULT 0, kept INTEGER NOT NULL DEFAULT 0, error TEXT);
         CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS audit(id INTEGER PRIMARY KEY, ts INTEGER NOT NULL, user TEXT NOT NULL, action TEXT NOT NULL, detail TEXT NOT NULL);",
    )?;
    // Columns added after the first release: embeddings of posts, narratives (centre) and refutations.
    for (t, c, ty) in [("posts", "emb", "BLOB"), ("narratives", "emb", "BLOB"), ("narratives", "emb_n", "INTEGER NOT NULL DEFAULT 0"), ("refutations", "emb", "BLOB"), ("wire", "summary", "TEXT NOT NULL DEFAULT ''"), ("wire", "tags", "TEXT NOT NULL DEFAULT ''")] {
        let has: bool = conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{t}') WHERE name='{c}'"))?.exists([])?;
        if !has {
            conn.execute(&format!("ALTER TABLE {t} ADD COLUMN {c} {ty}"), [])?;
        }
    }
    seed(&conn)?;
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
    let _ = conn.execute("INSERT INTO audit(ts,user,action,detail) VALUES (?1,?2,?3,?4)", params![now(), user, action, detail]);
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

pub fn meta_get(conn: &Connection, k: &str) -> Option<String> {
    conn.query_row("SELECT v FROM meta WHERE k=?1", params![k], |r| r.get(0)).ok()
}

pub fn meta_set(conn: &Connection, k: &str, v: &str) {
    let _ = conn.execute("INSERT INTO meta(k,v) VALUES (?1,?2) ON CONFLICT(k) DO UPDATE SET v=excluded.v", params![k, v]);
}

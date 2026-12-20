//! Running the platform: a tamper-evident audit journal, encrypted backups and a health summary.

use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- audit chain

/// Each journal line carries the hash of the previous one: changing or deleting a past line breaks every hash after it.
pub fn chain_hash(prev: &str, ts: i64, user: &str, action: &str, detail: &str) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(format!("{prev}|{ts}|{user}|{action}|{detail}").as_bytes()))
}

/// Gives a hash to every line written before the chain existed (once, in order).
pub fn backfill(conn: &Connection) {
    let rows: Vec<(i64, i64, String, String, String)> = conn
        .prepare("SELECT id,ts,user,action,detail FROM audit WHERE hash='' ORDER BY id")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    if rows.is_empty() {
        return;
    }
    let mut prev: String = conn.query_row("SELECT hash FROM audit WHERE hash<>'' ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap_or_default();
    for (id, ts, u, a, d) in rows {
        prev = chain_hash(&prev, ts, &u, &a, &d);
        let _ = conn.execute("UPDATE audit SET hash=?1 WHERE id=?2", params![prev, id]);
    }
}

pub struct Verdict {
    pub lines: i64,
    /// First line whose hash does not match, if any.
    pub broken_at: Option<i64>,
    pub head: String,
}

pub fn verify(conn: &Connection) -> Verdict {
    let mut prev = String::new();
    let mut lines = 0;
    let mut st = conn.prepare("SELECT id,ts,user,action,detail,hash FROM audit ORDER BY id").unwrap();
    let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?))).unwrap();
    for (id, ts, u, a, d, h) in rows.flatten() {
        lines += 1;
        let want = chain_hash(&prev, ts, &u, &a, &d);
        if want != h {
            return Verdict { lines, broken_at: Some(id), head: prev };
        }
        prev = want;
    }
    Verdict { lines, broken_at: None, head: prev }
}

// ---------------------------------------------------------------- backups

const KEEP: usize = 14;

/// A consistent copy of the database (VACUUM INTO), sealed with the master key. Returns the file written.
pub fn backup(conn: &Connection, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(".snapshot.tmp");
    let _ = std::fs::remove_file(&tmp);
    conn.execute("VACUUM INTO ?1", params![tmp.to_string_lossy()]).map_err(|e| e.to_string())?;
    let plain = std::fs::read(&tmp).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&tmp);
    let mut blob = b"ARGUSBK1".to_vec();
    blob.extend(crate::settings::seal(&plain));
    let out = dir.join(format!("argus-{}.bak", chrono::Utc::now().format("%Y%m%d-%H%M%S")));
    std::fs::write(&out, blob).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o600));
    }
    let mut all = list(dir);
    all.sort_by(|a, b| b.0.cmp(&a.0));
    for (name, _, _) in all.into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(dir.join(name));
    }
    Ok(out)
}

/// (file name, size, modified time), newest first.
pub fn list(dir: &Path) -> Vec<(String, u64, i64)> {
    let mut v: Vec<(String, u64, i64)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
            Some((e.file_name().to_string_lossy().to_string(), m.len(), t))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}

pub fn latest_age(dir: &Path) -> Option<i64> {
    list(dir).first().map(|x| crate::db::now() - x.2)
}

/// Decrypts a backup into plain SQLite bytes.
pub fn open_backup(file: &Path) -> Result<Vec<u8>, String> {
    let b = std::fs::read(file).map_err(|e| e.to_string())?;
    if !b.starts_with(b"ARGUSBK1") {
        return Err("ce fichier n'est pas une sauvegarde ARGUS".into());
    }
    crate::settings::unseal(&b[8..]).ok_or_else(|| "déchiffrement impossible : la clé argus.key ne correspond pas à cette sauvegarde, ou le fichier est altéré".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_chain_detects_edits_and_deletions() {
        let c = crate::db::open(":memory:").unwrap();
        for i in 0..5 {
            crate::db::audit(&c, "admin", "action", &format!("ligne {i}"));
        }
        let v = verify(&c);
        assert_eq!((v.lines, v.broken_at), (5, None));
        c.execute("UPDATE audit SET detail='falsifié' WHERE id=3", []).unwrap();
        assert_eq!(verify(&c).broken_at, Some(3));
        c.execute("UPDATE audit SET detail='ligne 2' WHERE id=3", []).unwrap();
        assert_eq!(verify(&c).broken_at, None);
        c.execute("DELETE FROM audit WHERE id=2", []).unwrap();
        assert_eq!(verify(&c).broken_at, Some(3));
    }

    #[test]
    fn backup_round_trip_is_encrypted_and_restorable() {
        let dir = std::env::temp_dir().join(format!("argus-bk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dbp = dir.join("a.db");
        let c = crate::db::open(dbp.to_str().unwrap()).unwrap();
        c.execute("INSERT INTO audit(ts,user,action,detail,hash) VALUES (1,'u','a','marqueur-secret-123','')", []).unwrap();
        let f = backup(&c, &dir.join("bk")).unwrap();
        let raw = std::fs::read(&f).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("marqueur-secret-123") && !raw.windows(15).any(|w| w == b"SQLite format 3"));
        let plain = open_backup(&f).unwrap();
        assert!(plain.starts_with(b"SQLite format 3"));
        std::fs::write(dir.join("r.db"), plain).unwrap();
        let r = Connection::open(dir.join("r.db")).unwrap();
        let d: String = r.query_row("SELECT detail FROM audit WHERE user='u'", [], |x| x.get(0)).unwrap();
        assert_eq!(d, "marqueur-secret-123");
        let mut tampered = raw.clone();
        let n = tampered.len();
        tampered[n - 3] ^= 1;
        std::fs::write(dir.join("t.bak"), tampered).unwrap();
        assert!(open_backup(&dir.join("t.bak")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

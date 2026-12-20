#![recursion_limit = "512"]
mod ai;
mod alerts;
mod auth;
mod classifier;
mod collect;
mod db;
mod embed;
mod images;
mod narrative;
mod nlp;
mod ops;
mod pdf;
mod refutations;
mod settings;
mod themes;
mod report;
mod web;

use std::io::Read;
use std::sync::Arc;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

const HELP: &str = "ARGUS — veille des récits et rumeurs publics

  argus adduser <nom> <admin|analyste|lecteur>   crée un compte (mot de passe : variable ARGUS_PASSWORD ou entrée standard)
  argus serve [--addr 127.0.0.1:8080] [--db argus.db] [--every 15] [--secure-cookie] [--no-2fa]
  argus report [--db argus.db] [--days 7] [--out rapport.pdf]   génère le rapport PDF
  argus model install [--db argus.db]            télécharge le modèle d'embeddings (une seule fois)
  argus regroup --yes [--db argus.db]            regroupe de nouveau les récits non qualifiés (après installation du modèle)
  argus alerts [--db argus.db]                   évalue et envoie les alertes en attente (sans collecte)
  argus export-pairs [--db argus.db] [--out paires.tsv]  exporte les paires d'entraînement issues de vos qualifications
  argus themes [--db argus.db]                   mesure la classification des thèmes par le sens (réglage des seuils)
  argus backup [--db argus.db] [--dir backups]    sauvegarde chiffrée de la base
  argus restore FICHIER.bak --db argus.db [--force]  restaure une sauvegarde (serveur arrêté)
  argus collect [--db argus.db] [--show-rejected]  un cycle de collecte puis arrêt (--show-rejected : titres écartés)

Le premier compte doit être créé en ligne de commande ; la double authentification (TOTP) est obligatoire.";

/// Loads KEY=VALUE lines from `.env` (or the file named by ARGUS_ENV_FILE) without overriding variables
/// that are already set. Lets SMTP, SMS and API keys live in one file kept out of git.
fn load_env_file() {
    let path = std::env::var("ARGUS_ENV_FILE").unwrap_or_else(|_| ".env".into());
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let mut n = 0;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        let v = if v.starts_with(['"', '\'']) { v.trim_matches(|c| c == '"' || c == '\'') } else { v.split(" #").next().unwrap_or("").trim() };
        let k = k.trim().trim_start_matches("export ");
        if !k.is_empty() && !v.is_empty() && std::env::var_os(k).is_none() {
            std::env::set_var(k, v);
            n += 1;
        }
    }
    eprintln!("configuration : {n} variable(s) lue(s) dans {path}");
}

/// Pairs for fine-tuning, one per line `label<TAB>text A<TAB>text B` (the format of `tools/regroupement-eval.tsv`).
/// Same story (1): posts the analysts left in the same qualified narrative. Different stories (0): posts of two
/// different qualified narratives.
fn export_pairs(conn: &rusqlite::Connection, out: &str) -> anyhow::Result<(usize, usize)> {
    use std::collections::HashMap;
    let rows: Vec<(i64, String)> = conn
        .prepare("SELECT p.narrative_id,p.title,p.summary FROM posts p JOIN narratives n ON n.id=p.narrative_id WHERE n.status IN ('vrai','faux','trompeur') ORDER BY p.narrative_id,p.published")?
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, embed::post_text(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?))))?
        .flatten()
        .collect();
    let mut by: HashMap<i64, Vec<String>> = HashMap::new();
    for (g, t) in rows {
        by.entry(g).or_default().push(t);
    }
    let clean = |t: &str| t.replace(['\t', '\n', '\r'], " ");
    let mut lines = Vec::new();
    let (mut pos, mut neg) = (0, 0);
    let mut ids: Vec<&i64> = by.keys().collect();
    ids.sort();
    for g in &ids {
        let v = &by[*g];
        for i in 0..v.len().min(6) {
            for j in i + 1..v.len().min(6) {
                lines.push(format!("1\t{}\t{}", clean(&v[i]), clean(&v[j])));
                pos += 1;
            }
        }
    }
    for (k, g) in ids.iter().enumerate() {
        let other = ids[(k + 1) % ids.len().max(1)];
        if other != *g {
            for (a, b) in by[*g].iter().take(4).zip(by[other].iter()) {
                lines.push(format!("0\t{}\t{}", clean(a), clean(b)));
                neg += 1;
            }
        }
    }
    std::fs::write(out, lines.join("\n") + "\n")?;
    Ok((pos, neg))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    load_env_file();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dbpath = arg(&args, "--db").unwrap_or_else(|| "argus.db".into());
    if matches!(args.first().map(String::as_str), Some("serve" | "collect" | "alerts" | "regroup" | "themes")) {
        if embed::init(&embed::model_dir(&dbpath)) {
            eprintln!("regroupement : embeddings (modèle multilingue local)");
        } else {
            eprintln!("regroupement : lexical (modèle non installé : argus model install)");
        }
    }
    match args.first().map(String::as_str) {
        Some("adduser") => {
            let (Some(name), Some(role)) = (args.get(1), args.get(2)) else { anyhow::bail!("{HELP}") };
            if !auth::ROLES.contains(&role.as_str()) {
                anyhow::bail!("rôle inconnu : {role} (admin, analyste ou lecteur)");
            }
            let pw = match std::env::var("ARGUS_PASSWORD") {
                Ok(p) => p,
                Err(_) => {
                    let mut s = String::new();
                    std::io::stdin().read_to_string(&mut s)?;
                    s.trim_end_matches(['\n', '\r']).to_string()
                }
            };
            if let Err(why) = auth::strong_enough(&pw) {
                anyhow::bail!("mot de passe trop faible : {why}");
            }
            let conn = db::open(&dbpath)?;
            let secret = auth::new_totp_secret();
            conn.execute(
                "INSERT INTO users(name,pass,role,totp,created) VALUES (?1,?2,?3,?4,?5)",
                rusqlite::params![name, auth::hash_password(&pw)?, role, secret, db::now()],
            )?;
            db::audit(&conn, "système", "compte créé", &format!("{name} ({role})"));
            println!("Compte « {name} » créé ({role}).");
            println!("Double authentification : scannez le QR code avec une application TOTP (FreeOTP, Aegis, Google Authenticator…)");
            let uri = auth::otpauth_uri(name, &secret);
            println!("Scannez ce QR code avec l'application :\n{}", auth::qr_terminal(&uri));
            println!("  (saisie manuelle : secret {secret})");
        }
        Some("alerts") => {
            // Groups what is pending, then evaluates and sends the alerts, without collecting.
            let conn = db::open(&dbpath)?;
            let ign = std::collections::HashSet::new();
            let app = web::App::new(conn, false);
            embed::fill_missing(&app.db).await;
            let _ = narrative::assign_pending(&app.db.lock().unwrap(), &ign);
            let o = alerts::run(&app.db, &app.http).await;
            println!("{} alerte(s), {} envoi(s)", o.alerts, o.sent);
            for e in o.errors {
                println!("  ! {e}");
            }
        }
        Some("report") => {
            let conn = db::open(&dbpath)?;
            let days: i64 = arg(&args, "--days").and_then(|v| v.parse().ok()).unwrap_or(7).clamp(1, 31);
            let out = arg(&args, "--out").unwrap_or_else(|| report::file_name(db::now()));
            std::fs::write(&out, report::build(&conn, days))?;
            println!("rapport écrit : {out}");
        }
        Some("regroup") => {
            let conn = db::open(&dbpath)?;
            if !args.iter().any(|a| a == "--yes") {
                anyhow::bail!("Cette commande défait les récits non qualifiés et regroupe leurs publications. Ajoutez --yes pour confirmer.");
            }
            let app = web::App::new(conn, false);
            // Vectors are recomputed: the text preparation may have changed since they were stored.
            let _ = app.db.lock().unwrap().execute("UPDATE posts SET emb=NULL", []);
            let n = embed::fill_missing(&app.db).await;
            // Everything else stored as a vector is in the old model's space too: refutations are embedded again,
            // and the themes by meaning are recomputed (their per-theme averages depend on the model).
            if let Some(e) = embed::get() {
                let c = app.db.lock().unwrap();
                let refs: Vec<(i64, String)> = c.prepare("SELECT id,title,body FROM refutations")?.query_map([], |r| Ok((r.get::<_, i64>(0)?, embed::post_text(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?))))?.flatten().collect();
                for (id, t) in refs {
                    if let Ok(v) = e.embed(&[t]) {
                        let _ = c.execute("UPDATE refutations SET emb=?1 WHERE id=?2", rusqlite::params![embed::to_blob(&v[0]), id]);
                    }
                }
            }
            {
                let c = app.db.lock().unwrap();
                let _ = c.execute("UPDATE wire SET themes_sem=0", []);
                let _ = c.execute("DELETE FROM meta WHERE k='themes_mu_v1'", []);
            }
            let (dissolved, placed) = narrative::regroup(&app.db.lock().unwrap(), &Default::default())?;
            println!("{n} publications vectorisées ; {dissolved} récits défaits, {placed} publications regroupées.");
        }
        Some("model") => {
            let dir = embed::model_dir(&dbpath);
            match args.get(1).map(String::as_str) {
                Some("install") if arg(&args, "--from").is_some() => {
                    // A model fine-tuned elsewhere (tools/finetune): same layout, checked before it replaces the current one.
                    let from = std::path::PathBuf::from(arg(&args, "--from").unwrap());
                    anyhow::ensure!(embed::installed(&from), "{} doit contenir config.json, model.safetensors et tokenizer.json", from.display());
                    embed::Embedder::load(&from).map_err(|e| anyhow::anyhow!("modèle illisible : {e:#}"))?;
                    if dir.exists() {
                        let old = dir.with_extension("avant");
                        let _ = std::fs::remove_dir_all(&old);
                        std::fs::rename(&dir, &old)?;
                        println!("Ancien modèle conservé dans {}", old.display());
                    }
                    std::fs::create_dir_all(&dir)?;
                    for f in ["config.json", "model.safetensors", "tokenizer.json"] {
                        std::fs::copy(from.join(f), dir.join(f))?;
                    }
                    println!("Modèle affiné installé dans {}. Relancez le serveur, puis « argus regroup --yes » pour regrouper de nouveau les récits non qualifiés.", dir.display());
                }
                Some("install") => {
                    println!("Modèle d'embeddings multilingue (≈ 470 Mo) vers {}", dir.display());
                    embed::install(&dir).await?;
                    embed::Embedder::load(&dir)?;
                    println!("Modèle installé et vérifié.");
                }
                Some("test") => {
                    let texts: Vec<String> = args[2..].iter().filter(|a| !a.starts_with("--") && *a != &dbpath).cloned().collect();
                    let e = embed::Embedder::load(&dir)?;
                    let t0 = std::time::Instant::now();
                    let v = e.embed(&texts)?;
                    eprintln!("{} textes en {} ms", texts.len(), t0.elapsed().as_millis());
                    for i in 0..texts.len() {
                        for j in i + 1..texts.len() {
                            println!("{:.3}  [{}] ~ [{}]", embed::cos(&v[i], &v[j]), i, j);
                        }
                    }
                }
                Some("eval") => {
                    // tools/regroupement-eval.tsv: label<TAB>text A<TAB>text B (1 = same story)
                    let file = args.get(2).ok_or_else(|| anyhow::anyhow!("fichier .tsv manquant"))?;
                    let rows: Vec<(bool, String, String)> = std::fs::read_to_string(file)?
                        .lines()
                        .filter_map(|l| {
                            let mut p = l.split('\t');
                            Some((p.next()? == "1", p.next()?.to_string(), p.next()?.to_string()))
                        })
                        .collect();
                    let e = embed::Embedder::load(&dir)?;
                    let none = std::collections::HashSet::new();
                    let mut scored: Vec<(bool, f32, f32, String, String)> = Vec::new();
                    for (pos, a, b) in rows {
                        let v = e.embed(&[a.clone(), b.clone()])?;
                        let lex = nlp::cosine(&nlp::vector(&a, "", &none), &nlp::vector(&b, "", &none));
                        scored.push((pos, embed::cos(&v[0], &v[1]), lex, a, b));
                    }
                    for (pos, c, l, a, b) in &scored {
                        println!("{} emb {:.2} lex {:.2}  {} | {}", if *pos { "+" } else { "-" }, c, l, a.chars().take(48).collect::<String>(), b.chars().take(48).collect::<String>());
                    }
                    let report = |name: &str, idx: usize| {
                        let pick = |s: &(bool, f32, f32, String, String)| if idx == 0 { s.1 } else { s.2 };
                        let mut best = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                        for t in (0..100).map(|i| i as f32 / 100.0) {
                            let (mut tp, mut fp, mut fneg) = (0.0f32, 0.0f32, 0.0f32);
                            for s in &scored {
                                let join = pick(s) >= t;
                                match (s.0, join) { (true, true) => tp += 1.0, (false, true) => fp += 1.0, (true, false) => fneg += 1.0, _ => {} }
                            }
                            let (p, r) = (if tp + fp > 0.0 { tp / (tp + fp) } else { 1.0 }, tp / (tp + fneg).max(1.0));
                            let f = if p + r > 0.0 { 2.0 * p * r / (p + r) } else { 0.0 };
                            if f > best.0 { best = (f, t, p, r); }
                        }
                        println!("{name} : meilleur seuil {:.2} -> F1 {:.2} (précision {:.2}, rappel {:.2})", best.1, best.0, best.2, best.3);
                    };
                    println!("{} paires", scored.len());
                    report("embeddings", 0);
                    report("lexical   ", 1);
                }
                _ => println!("argus model install | argus model test \"texte A\" \"texte B\" …"),
            }
        }
        Some("export-pairs") => {
            // Training data made by the analysts' own decisions: argus export-pairs --out paires.tsv
            let conn = db::open(&dbpath)?;
            let out = arg(&args, "--out").unwrap_or_else(|| "paires.tsv".into());
            let (n_pos, n_neg) = export_pairs(&conn, &out)?;
            println!("{n_pos} paires « même histoire » et {n_neg} paires « histoires différentes » écrites dans {out}");
            if n_pos < 200 || n_neg < 200 {
                println!("C'est trop peu pour affiner un modèle (comptez au moins quelques centaines de paires de chaque sorte, issues de récits qualifiés). Qualifiez davantage de récits, ou détachez les publications mal rangées.");
            }
            return Ok(());
        }
        Some("themes") => {
            let conn = db::open(&dbpath)?;
            themes::report(&conn);
            return Ok(());
        }
        Some("backup") => {
            let conn = db::open(&dbpath)?;
            let dir = std::path::PathBuf::from(arg(&args, "--dir").unwrap_or_else(|| "backups".into()));
            let f = ops::backup(&conn, &dir).map_err(|e| anyhow::anyhow!(e))?;
            println!("Sauvegarde chiffrée écrite : {}", f.display());
            println!("Elle ne se déchiffre qu'avec le fichier argus.key placé à côté de la base : conservez-en une copie ailleurs.");
            return Ok(());
        }
        Some("restore") => {
            // argus restore FICHIER.bak --db data/argus.db [--force]
            let file = args.get(1).filter(|a| !a.starts_with("--")).ok_or_else(|| anyhow::anyhow!("usage : argus restore FICHIER.bak --db data/argus.db [--force]"))?;
            let mem = rusqlite::Connection::open_in_memory()?;
            settings::init(&dbpath, &mem);
            let plain = ops::open_backup(std::path::Path::new(file)).map_err(|e| anyhow::anyhow!(e))?;
            let target = std::path::Path::new(&dbpath);
            if target.exists() {
                if !args.iter().any(|a| a == "--force") {
                    anyhow::bail!("{dbpath} existe déjà : arrêtez le serveur puis relancez avec --force (l'ancienne base est conservée en .avant-restauration)");
                }
                std::fs::rename(target, format!("{dbpath}.avant-restauration"))?;
                for ext in ["-wal", "-shm"] {
                    let _ = std::fs::remove_file(format!("{dbpath}{ext}"));
                }
            }
            std::fs::write(target, plain)?;
            let conn = db::open(&dbpath)?;
            println!("Base restaurée ({} lignes de journal, chaîne {}).", conn.query_row("SELECT COUNT(*) FROM audit", [], |r| r.get::<_, i64>(0))?, if ops::verify(&conn).broken_at.is_none() { "intacte" } else { "ROMPUE" });
            return Ok(());
        }
        Some("health") => {
            // Used by the container health check: no curl in the image.
            use std::io::{Read as _, Write as _};
            let addr = arg(&args, "--addr").unwrap_or_else(|| "127.0.0.1:8080".into());
            let ok = std::net::TcpStream::connect_timeout(&addr.parse()?, std::time::Duration::from_secs(3))
                .and_then(|mut c| {
                    c.set_read_timeout(Some(std::time::Duration::from_secs(3)))?;
                    c.write_all(b"GET /healthz HTTP/1.0\r\n\r\n")?;
                    let mut r = String::new();
                    c.read_to_string(&mut r)?;
                    Ok(r.starts_with("HTTP/1.0 200") || r.starts_with("HTTP/1.1 200"))
                })
                .unwrap_or(false);
            std::process::exit(if ok { 0 } else { 1 });
        }
        Some("collect") => {
            let conn = db::open(&dbpath)?;
            let app = web::App::new(conn, false);
            let r = collect::run_cycle(&app.db, &app.http).await;
            println!("{} lues, {} nouvelles, {} hors sujet écartées, {} regroupées", r.fetched, r.added, r.filtered, r.grouped);
            if args.iter().any(|a| a == "--show-rejected") {
                for t in &r.rejected {
                    println!("  ✕ {t}");
                }
            }
            for e in r.errors {
                println!("  ! {e}");
            }
        }
        Some("serve") => {
            let addr = arg(&args, "--addr").unwrap_or_else(|| "127.0.0.1:8080".into());
            let every: u64 = arg(&args, "--every").and_then(|v| v.parse().ok()).unwrap_or(15).max(1);
            let mut app = web::App::new(db::open(&dbpath)?, args.iter().any(|a| a == "--secure-cookie"));
            app.backup_dir = std::path::Path::new(&dbpath).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")).join("backups");
            app.report_dir = std::path::Path::new(&dbpath).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")).join("reports");
            if args.iter().any(|a| a == "--no-2fa") {
                if !(addr.starts_with("127.") || addr.starts_with("localhost")) {
                    anyhow::bail!("--no-2fa est réservé aux essais locaux : l'adresse d'écoute doit être 127.0.0.1");
                }
                app.no_2fa = true;
                eprintln!("ESSAI : double authentification désactivée (mot de passe seul). Ne jamais utiliser en production.");
            }
            let app = Arc::new(app);
            let bg = app.clone();
            let pics = app.clone();
            tokio::spawn(async move {
                // Pictures: read the pages of articles that came without one, then fingerprint what is new.
                tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                loop {
                    let got = images::enrich_pending(&pics.db, &pics.http, 20).await;
                    let hashed = images::hash_pending(&pics.db, &pics.http, 40).await;
                    let themed = themes::fill_pending(&pics.db).await;
                    if themed > 0 {
                        eprintln!("thèmes : {themed} articles classés par le sens");
                    }
                    if got + hashed > 0 {
                        eprintln!("images : {got} trouvées dans les pages d'articles, {hashed} empreintes calculées");
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(90)).await;
                }
            });
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                // Direct media feeds every 3 minutes; the full cycle (Google News, GDELT, networks) every `every` minutes.
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(180.min(every * 60)));
                let per_full = (every * 60 / 180).max(1);
                let mut n = 0u64;
                loop {
                    tick.tick().await;
                    n += 1;
                    let full = n == 1 || n % per_full == 0;
                    let r = if full { collect::run_cycle(&bg.db, &bg.http).await } else { collect::run_media(&bg.db, &bg.http).await };
                    if !full && r.added == 0 {
                        continue;
                    }
                    {
                        let c = bg.db.lock().unwrap();
                        let dir = bg.backup_dir.clone();
                        if ops::latest_age(&dir).map_or(true, |a| a > 86_400) {
                            match ops::backup(&c, &dir) {
                                Ok(f) => eprintln!("sauvegarde chiffrée : {}", f.display()),
                                Err(e) => eprintln!("sauvegarde impossible : {e}"),
                            }
                        }
                    }
                    eprintln!("collecte : {} lues, {} nouvelles, {} regroupées, {} erreurs", r.fetched, r.added, r.grouped, r.errors.len());
                    let daily = {
                        let c = bg.db.lock().unwrap();
                        if let Some(p) = report::weekly_if_due(&c, &bg.report_dir) {
                            eprintln!("rapport hebdomadaire écrit : {}", p.display());
                        }
                        if report::daily_due(&c) { Some((report::build(&c, 1), report::digest_text(&c), alerts::recipients_daily(&c))) } else { None }
                    };
                    if let Some((pdf, text, rcpts)) = daily {
                        let ch = alerts::channels();
                        let name = format!("argus-quotidien-{}.pdf", chrono::Utc::now().format("%Y%m%d"));
                        let _ = std::fs::create_dir_all(&bg.report_dir).and_then(|_| std::fs::write(bg.report_dir.join(&name), &pdf));
                        let mut sent = 0;
                        for a in &rcpts {
                            match &ch.smtp {
                                Some(s) => match alerts::send_email_pdf(s, a, "[ARGUS] Rapport quotidien", &text, &name, pdf.clone()).await {
                                    Ok(()) => sent += 1,
                                    Err(e) => eprintln!("rapport quotidien vers {} : {e}", alerts::mask(a)),
                                },
                                None => break,
                            }
                        }
                        let c = bg.db.lock().unwrap();
                        if sent > 0 || rcpts.is_empty() || ch.smtp.is_none() {
                            report::mark_daily(&c);
                        }
                        db::audit(&c, "système", "rapport quotidien", &format!("{name} · {sent} envoi(s)"));
                    }
                }
            });
            let listener = tokio::net::TcpListener::bind(&addr).await?;
            eprintln!("ARGUS en ligne sur http://{addr}  (collecte toutes les {every} min)");
            if !addr.starts_with("127.") && !addr.starts_with("localhost") {
                eprintln!("attention : exposé hors de cette machine — placez-le derrière HTTPS (proxy inverse) et utilisez --secure-cookie");
            }
            axum::serve(listener, web::router(app)).with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; }).await?;
        }
        _ => println!("{HELP}"),
    }
    Ok(())
}

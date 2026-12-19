mod alerts;
mod auth;
mod collect;
mod db;
mod narrative;
mod nlp;
mod pdf;
mod refutations;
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
  argus alerts [--db argus.db]                   évalue et envoie les alertes en attente (sans collecte)
  argus collect [--db argus.db] [--show-rejected]  un cycle de collecte puis arrêt (--show-rejected : titres écartés)

Le premier compte doit être créé en ligne de commande ; la double authentification (TOTP) est obligatoire.";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dbpath = arg(&args, "--db").unwrap_or_else(|| "argus.db".into());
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
            let _ = narrative::assign_pending(&conn, &ign);
            let app = web::App::new(conn, false);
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
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(every * 60));
                loop {
                    tick.tick().await;
                    let r = collect::run_cycle(&bg.db, &bg.http).await;
                    eprintln!("collecte : {} lues, {} nouvelles, {} regroupées, {} erreurs", r.fetched, r.added, r.grouped, r.errors.len());
                    let c = bg.db.lock().unwrap();
                    if let Some(p) = report::weekly_if_due(&c, &bg.report_dir) {
                        eprintln!("rapport hebdomadaire écrit : {}", p.display());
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

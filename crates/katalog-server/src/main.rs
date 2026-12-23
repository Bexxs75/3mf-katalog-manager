use katalog_server::config::Config;
use std::{io::IsTerminal, path::PathBuf};

const HELP: &str = "katalog-server – Katalog im Browser (nur lesend; Schreibmodus, Upload und Dateiverwaltung nur auf ausdrückliche Einstellung)\n\nVerwendung: katalog-server [--help | --version | set-password | health]\n\nKATALOG_DB                Pfad der catalog.db (Pflicht). Fehlt sie, legt der Start einen leeren Katalog an;\n                         eine ältere aktualisiert er nach geprüfter Sicherung (Ordner update-backups).\n                         Beides auch im Lesemodus, nie bei KATALOG_LOCK=off.\nKATALOG_ROOTS             Erlaubte Dateiwurzeln (Pflicht; Unix :, Windows ;)\nKATALOG_SOURCE_ROOTS      Quellwurzeln (Unix :, Windows ;), leer = aus\n                         Bestehende Verzeichnisse; getrennt von Trash, Upload und Auth.\nKATALOG_PRINTER_ALLOW     Hosts/IP/CIDR, kommagetrennt, ohne Ports; leer = aus\n                         Zusätzlich zur Heimnetz-Prüfung; Metadata-Adressen gesperrt.\nKATALOG_AUTH_FILE         Passwortdatei (Vorgabe: neben catalog.db/web-auth.json)\nKATALOG_PASSWORD          Passwort nur zur Ersteinrichtung\nKATALOG_PASSWORD_FILE     Alternativ Passwortdatei nur zur Ersteinrichtung\nKATALOG_STATIC_DIR        Optionales Web-Build-Verzeichnis statt Smoke-Seite\nKATALOG_BIND              IP:Port (Vorgabe 127.0.0.1:8080)\nKATALOG_ALLOWED_HOSTS     Erlaubte Hosts, kommagetrennt, optional mit Port\n                         IPv6 in Klammern; Loopback-Vorgabe: localhost,\n                         127.0.0.1, [::1] jeweils mit Bind-Port.\n                         Bei anderer Bindung Pflicht (Start bricht sonst ab).\nKATALOG_ALLOW_NO_AUTH=1    Nur bei Loopback: Anmeldung und CSRF abschalten\nKATALOG_LOCK=off          Instanzsperre abschalten (SMB/NFS; Zugriff selbst koordinieren)\nKATALOG_TRUST_PROXY=1      Forwarded-Header für Client-IP und HTTPS vertrauen\n                         Erfordert KATALOG_TRUSTED_PROXIES, sonst startet der Server nicht.\nKATALOG_TRUSTED_PROXIES   IP/CIDR oder Hostnamen der Reverse-Proxys (kommagetrennt, z. B. 172.18.0.5,::1,node64-app; nur feste Proxy-Adressen, kein ganzes Netz).\n                         Ein Hostname gilt über seine aufgelösten Adressen (Start, danach alle 30 s; höchstens 16 je Name).\n                         Nur Header von diesen Peers zählen; ein vom Proxy gesetztes\n                         X-Forwarded-For wird von rechts abgebaut, die erste nicht\n                         vertraute Adresse ist der Client. /0 ist nicht erlaubt.\n\nUnbekannte KATALOG_*-Variablen (z. B. Tippfehler) meldet der Start mit WARNUNG und Vorschlag.\n\nWurzeln dürfen nicht von Fremden beschreibbar sein.\nBei KATALOG_TRUST_PROXY=1 darf der Server nur hinter einem abschirmenden Proxy stehen.\nDer Proxy muss X-Forwarded-For anhängen oder überschreiben.\nKATALOG_ALLOW_NO_AUTH=1 darf nicht mit KATALOG_TRUST_PROXY=1 kombiniert werden.\nCookies (katalog_session) sind nicht nach Port getrennt: Andere HTTP-Dienste\nauf demselben Host erhalten das Cookie. Eigenen Host-/Domainnamen verwenden.\nEin erzeugtes Zufallspasswort steht nicht im Log, sondern in web-initial-password.txt\nneben der Passwortdatei (Rechte 0600); nach dem ersten Anmelden ändern, die Datei\nwird dann entfernt.\nDer Server bietet kein HTTPS; vorgesehen für Heimnetz/VPN.\nOhne Passwortdatei erfolgt eine Ersteinrichtung mit zufälligem Einmalpasswort.\nset-password liest ein neues Passwort von stdin (Terminal: zweimal, Eingabe sichtbar),\nverlangt 12 bis 128 Zeichen und speichert es atomar. Keine Passwortargumente.\nReserviert: web-fsops.json, web-uploads.json, web-restore.json, web-initial-password.txt und .bak-*.\nhealth fragt /api/health auf der eigenen Bindung (KATALOG_BIND, erster Eintrag von\nKATALOG_ALLOWED_HOSTS als Host); Exit-Code 0 = gesund, 1 = nicht erreichbar oder Fehler.\nGedacht für HEALTHCHECK im Container ohne curl.\nAuth darf DB, SQLite-Begleitdateien und <DB>.lock nicht ersetzen.\nOhne KATALOG_DB gelten dafür die festen Namen ab catalog.db.\nEin bereits laufender Server muss danach neu gestartet werden.\nstep-worker ist ein interner Unterbefehl der STEP-Vorschau und nicht zum Aufruf gedacht.\n";

fn main() {
    // The STEP worker must sandbox itself while it is still the only thread, so it is
    // dispatched before the async runtime starts its worker threads.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("step-worker") {
        std::process::exit(katalog_server::step_worker::worker_main(&args[1..]));
    }
    katalog_server::logger::init();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("Fehler: Laufzeit nicht startbar: {e}");
            std::process::exit(1);
        }
    };
    if let Err(message) = runtime.block_on(run()) {
        eprintln!("Fehler: {message}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [arg] if arg == "--help" => {
            println!("{HELP}");
            return Ok(());
        }
        [arg] if arg == "--version" => {
            println!("katalog-server {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [arg] if arg == "set-password" => {
            let path = match std::env::var_os("KATALOG_AUTH_FILE") {
                Some(path) if !path.is_empty() => PathBuf::from(path),
                _ => {
                    let db = PathBuf::from(
                        std::env::var_os("KATALOG_DB")
                            .filter(|p| !p.is_empty())
                            .ok_or("KATALOG_AUTH_FILE oder KATALOG_DB muss gesetzt sein")?,
                    );
                    db.parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or_else(|| std::path::Path::new("."))
                        .join("web-auth.json")
                }
            };
            let db = std::env::var_os("KATALOG_DB")
                .filter(|p| !p.is_empty())
                .map(PathBuf::from);
            katalog_server::config::validate_password_path(db.as_deref(), &path)?;
            let stdin = std::io::stdin();
            let terminal = stdin.is_terminal();
            katalog_server::password::set_password(&path, &mut stdin.lock(), terminal).await?;
            eprintln!("Passwort gespeichert. Einen laufenden Server bitte neu starten.");
            return Ok(());
        }
        [arg] if arg == "health" => {
            return katalog_server::health::run(|key| std::env::var(key).ok());
        }
        [] => {}
        _ => return Err("Unbekannte Argumente; siehe --help".into()),
    }
    // Before the config is parsed: a misspelt name may be exactly why parsing fails.
    let env = std::env::vars_os().map(|(k, v)| {
        (
            k.to_string_lossy().into_owned(),
            v.to_string_lossy().into_owned(),
        )
    });
    for warning in katalog_server::env_check::warnings(env) {
        eprintln!("WARNUNG: {warning}");
    }
    let config = Config::from_env()?;
    let bind = config.bind;
    let mode = config.mode_description();
    let trusted_proxies = config.trusted_proxies.clone();
    if config.trust_proxy {
        eprintln!("Proxy-Header (X-Forwarded-For/-Proto) gelten nur von den Peers aus KATALOG_TRUSTED_PROXIES; alle anderen Peers werden mit ihrer eigenen Adresse behandelt.");
        for warning in config.trusted_proxies.loopback_warnings(bind) {
            eprintln!("WARNUNG: KATALOG_TRUSTED_PROXIES: {warning}");
        }
        for net in config.trusted_proxies.broad_entries() {
            eprintln!("WARNUNG: KATALOG_TRUSTED_PROXIES enthält das breite Netz {net}. Wer aus diesem Netz verbindet, kann X-Forwarded-For frei setzen und damit die Anmeldesperre pro Client umgehen. Empfohlen: nur die feste Adresse des Proxys (IPv4 /32, IPv6 /128).");
        }
    }
    // Host names are resolved now (result in the log) and then kept fresh in the background.
    trusted_proxies
        .start_resolver(std::sync::Arc::new(katalog_server::config::SystemResolver))
        .await;
    let app = katalog_server::initialize(config).await?;
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| format!("Adresse {bind} kann nicht geöffnet werden: {e}"))?;
    let address = listener
        .local_addr()
        .map_err(|e| format!("Adresse nicht lesbar: {e}"))?;
    eprintln!("http://{address} – Katalog {mode}");
    // Trusted proxies are exempt from the per-peer limit; every other peer is limited by its own address.
    katalog_server::transport::serve(
        listener,
        app,
        Some(katalog_server::transport::MAX_CONNECTIONS_PER_PEER),
        trusted_proxies,
        katalog_server::transport::shutdown_signal(),
    )
    .await
    .map_err(|e| format!("HTTP-Server fehlgeschlagen: {e}"))
}

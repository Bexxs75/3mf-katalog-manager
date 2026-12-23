//! Start-up check of the `KATALOG_*` environment: a misspelt variable name is otherwise
//! ignored without a word (Forgejo #98: `KATALOG_TRUSTED_PROXY` instead of
//! `KATALOG_TRUST_PROXY` made the login fail at the Origin check behind an HTTPS proxy).
//!
//! `KNOWN` must list every name the server binary reads. The test
//! `known_names_match_the_source` compares it with every `"KATALOG_…"` literal in
//! `katalog-server/src` and `katalog-core/src`, so a new variable without an entry here
//! (or a stale entry) fails the test suite.

/// Every `KATALOG_*` variable the server binary (including `health`, `set-password`,
/// `step-worker` and `katalog-core`) reads.
pub const KNOWN: &[&str] = &[
    "KATALOG_ALLOWED_HOSTS",
    "KATALOG_ALLOW_NO_AUTH",
    "KATALOG_ARCHIVE_MAX_MB",
    "KATALOG_AUTH_FILE",
    "KATALOG_BIND",
    "KATALOG_COMPANION_MAX_MB",
    "KATALOG_DB",
    "KATALOG_FILE_OPS",
    "KATALOG_FILE_OPS_ACK",
    "KATALOG_FILE_OPS_DAILY_LIMIT",
    "KATALOG_IMPORT_MAX_MESH_MB",
    "KATALOG_IMPORT_MAX_TRIANGLES",
    "KATALOG_IMPORT_MAX_UNPACKED_MB",
    "KATALOG_IMPORT_MAX_VERTICES",
    "KATALOG_LOCK",
    "KATALOG_PASSWORD",
    "KATALOG_PASSWORD_FILE",
    "KATALOG_PRINTER_ALLOW",
    "KATALOG_ROOTS",
    "KATALOG_SLICER_LINKS",
    "KATALOG_SLICER_LINK_TTL_SECONDS",
    "KATALOG_SOURCE_ROOTS",
    "KATALOG_STATIC_DIR",
    "KATALOG_STEP_WORKER_SELFTEST",
    "KATALOG_STEP_WORKER_SELFTEST_PATH",
    "KATALOG_TRUSTED_PROXIES",
    "KATALOG_TRUST_PROXY",
    "KATALOG_UPLOAD_DIR",
    "KATALOG_UPLOAD_MAX_FILES",
    "KATALOG_UPLOAD_MAX_MB",
    "KATALOG_WRITE",
];

/// Names that exist elsewhere in the project but are not read by this server. They still
/// get a warning, with a note where they belong.
const ELSEWHERE: &[(&str, &str)] = &[
    ("KATALOG_BIND_IP", "Sie ist nur eine Compose-Variable für die Portfreigabe in docker-compose.yml (.env), der Server liest sie nicht"),
    ("KATALOG_PORT", "Sie ist nur eine Compose-Variable für die Portfreigabe in docker-compose.yml (.env), der Server liest sie nicht"),
    ("KATALOG_PUBLIC_URL", "Sie gilt nur für das Desktop-Image (docker/), der Webserver liest sie nicht"),
    ("KATALOG_ALLOWED_ROOTS", "Sie gilt nur für das Desktop-Image (docker/), der Webserver liest sie nicht"),
    ("KATALOG_WEB_PORT", "Sie gilt nur für das Desktop-Image (docker/), der Webserver liest sie nicht"),
    ("KATALOG_WEB_HIDDEN", "Sie gilt nur für das Desktop-Image (docker/), der Webserver liest sie nicht"),
];

/// Switches that are only on with the exact value `1`; anything else silently means off.
const FLAGS: &[&str] = &[
    "KATALOG_TRUST_PROXY",
    "KATALOG_WRITE",
    "KATALOG_FILE_OPS",
    "KATALOG_ALLOW_NO_AUTH",
];

const PREFIX: &str = "KATALOG_";

/// Warnings (one line each, without the `WARNUNG: ` prefix) for the given environment.
/// Never fails: unknown names do not stop the server.
pub fn warnings<I, K, V>(vars: I) -> Vec<String>
where
    I: IntoIterator<Item = (K, V)>,
    K: AsRef<str>,
    V: AsRef<str>,
{
    let vars: Vec<(String, String)> = vars
        .into_iter()
        .map(|(k, v)| (k.as_ref().to_owned(), v.as_ref().to_owned()))
        .filter(|(k, _)| k.to_ascii_uppercase().starts_with(PREFIX))
        .collect();
    let get = |name: &str| {
        vars.iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    let mut out = Vec::new();
    for (name, value) in &vars {
        if KNOWN.contains(&name.as_str()) {
            continue;
        }
        let mut line = format!("Unbekannte Umgebungsvariable {name}");
        if value.is_empty() {
            line.push_str(" (gesetzt, aber leer)");
        }
        line.push_str(" wird ignoriert.");
        if let Some((_, note)) = ELSEWHERE.iter().find(|(n, _)| *n == name) {
            line.push_str(&format!(" {note}."));
        } else if let Some(suggestion) = suggest(name) {
            line.push_str(&format!(" Meinst du {suggestion}?"));
        }
        out.push(line);
    }
    for flag in FLAGS {
        match get(flag) {
            Some("") => out.push(format!(
                "{flag} ist leer (leer = aus); zum Einschalten {flag}=1 setzen."
            )),
            Some(v) if v != "1" && v != "0" => out.push(format!(
                "{flag}=\"{v}\" gilt als aus; zum Einschalten {flag}=1 setzen."
            )),
            _ => {}
        }
    }
    if get("KATALOG_TRUSTED_PROXIES").is_some_and(|v| !v.trim().is_empty())
        && get("KATALOG_TRUST_PROXY") != Some("1")
    {
        out.push(
            "KATALOG_TRUSTED_PROXIES ist gesetzt, aber KATALOG_TRUST_PROXY nicht auf 1: Proxy-Header (X-Forwarded-For/-Proto) werden ignoriert. Hinter einem HTTPS-Proxy scheitert die Anmeldung dann an der Origin-Prüfung."
                .into(),
        );
    }
    out
}

/// Closest known names: edit distance at most 3, or one name a prefix of the other.
/// Ties are all offered ("A oder B").
fn suggest(name: &str) -> Option<String> {
    let upper = name.to_ascii_uppercase();
    if KNOWN.contains(&upper.as_str()) {
        return Some(upper);
    }
    let rest = &upper[PREFIX.len()..];
    let candidates: Vec<(usize, &str)> = KNOWN
        .iter()
        .copied()
        .filter_map(|known| {
            let distance = levenshtein(&upper, known);
            let known_rest = &known[PREFIX.len()..];
            let prefix =
                !rest.is_empty() && (known_rest.starts_with(rest) || rest.starts_with(known_rest));
            (distance <= 3 || prefix).then_some((distance, known))
        })
        .collect();
    let best = candidates.iter().map(|(d, _)| *d).min()?;
    let names: Vec<&str> = candidates
        .iter()
        .filter(|(d, _)| *d == best)
        .map(|(_, k)| *k)
        .collect();
    Some(names.join(" oder "))
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitute = previous + usize::from(ca != *cb);
            previous = row[j + 1];
            row[j + 1] = substitute.min(row[j] + 1).min(previous + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, path::Path};

    fn warn(vars: &[(&str, &str)]) -> Vec<String> {
        warnings(vars.iter().copied())
    }

    #[test]
    fn a_misspelt_trust_proxy_is_reported_with_a_suggestion() {
        let out = warn(&[("KATALOG_TRUSTED_PROXY", "1")]);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(
            out[0].contains("Unbekannte Umgebungsvariable KATALOG_TRUSTED_PROXY"),
            "{out:?}"
        );
        assert!(out[0].contains("Meinst du KATALOG_TRUST_PROXY?"), "{out:?}");
        let out = warn(&[("KATALOG_TRUST_PROXIES", "1")]);
        assert!(
            out[0].contains("Meinst du KATALOG_TRUSTED_PROXIES?"),
            "{out:?}"
        );
        // Runningman (#98): both names swapped; the combined hint names the real cause.
        let out = warn(&[
            ("KATALOG_TRUSTED_PROXY", "172.18.0.5/32"),
            ("KATALOG_TRUSTED_PROXIES", "1"),
        ]);
        assert_eq!(out.len(), 2, "{out:?}");
        assert!(
            out[1].contains("KATALOG_TRUST_PROXY nicht auf 1"),
            "{out:?}"
        );
        let out = warn(&[("KATALOG_ALOWED_HOSTS", "a")]);
        assert!(
            out[0].contains("Meinst du KATALOG_ALLOWED_HOSTS?"),
            "{out:?}"
        );
        let out = warn(&[("katalog_trust_proxy", "1")]);
        assert!(out[0].contains("Meinst du KATALOG_TRUST_PROXY?"), "{out:?}");
    }

    #[test]
    fn a_name_far_from_every_known_one_gets_no_suggestion() {
        let out = warn(&[("KATALOG_XYZZY_QUUX_FROBNICATE", "1")]);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(!out[0].contains("Meinst du"), "{out:?}");
    }

    #[test]
    fn every_known_name_and_other_prefixes_stay_silent() {
        let vars: Vec<(&str, &str)> = KNOWN
            .iter()
            .map(|k| {
                (
                    *k,
                    if FLAGS.contains(k) || *k == "KATALOG_TRUSTED_PROXIES" {
                        "1"
                    } else {
                        "x"
                    },
                )
            })
            .chain([("PATH", "/bin"), ("KATALOGUE", "x"), ("HOME", "/root")])
            .collect();
        assert_eq!(warn(&vars), Vec::<String>::new());
        assert!(KNOWN.len() >= 25);
    }

    #[test]
    fn an_empty_value_counts_as_set_but_empty() {
        let out = warn(&[("KATALOG_TRUSTED_PROXY", "")]);
        assert!(out[0].contains("(gesetzt, aber leer)"), "{out:?}");
        let out = warn(&[("KATALOG_TRUST_PROXY", "")]);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(
            out[0].contains("leer = aus") && out[0].contains("KATALOG_TRUST_PROXY=1"),
            "{out:?}"
        );
        let out = warn(&[("KATALOG_WRITE", "true")]);
        assert!(
            out[0].contains("KATALOG_WRITE=\"true\" gilt als aus"),
            "{out:?}"
        );
        assert_eq!(warn(&[("KATALOG_WRITE", "0")]), Vec::<String>::new());
    }

    #[test]
    fn trusted_proxies_without_trust_proxy_is_reported() {
        let out = warn(&[("KATALOG_TRUSTED_PROXIES", "172.18.0.5/32")]);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(
            out[0].contains("KATALOG_TRUST_PROXY nicht auf 1"),
            "{out:?}"
        );
        assert_eq!(
            warn(&[
                ("KATALOG_TRUSTED_PROXIES", "172.18.0.5/32"),
                ("KATALOG_TRUST_PROXY", "1")
            ]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn names_of_other_images_say_where_they_belong() {
        let out = warn(&[("KATALOG_PUBLIC_URL", "https://katalog.example")]);
        assert!(out[0].contains("Desktop-Image"), "{out:?}");
        let out = warn(&[("KATALOG_PORT", "8080")]);
        assert!(
            out[0].contains("Compose-Variable") && !out[0].contains("Meinst du"),
            "{out:?}"
        );
    }

    #[test]
    fn levenshtein_basics() {
        assert_eq!(levenshtein("abc", "abc"), 0);
        assert_eq!(levenshtein("abc", "abd"), 1);
        assert_eq!(
            levenshtein("KATALOG_TRUSTED_PROXY", "KATALOG_TRUSTED_PROXIES"),
            3
        );
        assert_eq!(
            levenshtein("KATALOG_TRUSTED_PROXY", "KATALOG_TRUST_PROXY"),
            2
        );
        assert_eq!(levenshtein("", "ab"), 2);
    }

    /// Literals only used by tests (child processes, ignored manual tests); never read in production.
    const TEST_ONLY: &[&str] = &[
        "KATALOG_CORE_HOT_JOURNAL_TEST",
        "KATALOG_CORE_SERVER_START_TEST",
        "KATALOG_LARGE_BUDGET",
        "KATALOG_LARGE_MODEL",
        "KATALOG_LOCK_TEST_BUSY",
        "KATALOG_LOCK_TEST_DB",
        "KATALOG_LOCK_TEST_OPTOUT",
        "KATALOG_RSS_ARCHIVE",
        "KATALOG_RSS_DEST",
        "KATALOG_STEP_EMFILE_TEST_CHILD",
        "KATALOG_STEP_FILTER_TEST_CHILD",
        "KATALOG_TEST_AUDIT_CHILD",
        "KATALOG_TEST_IMAGE_AUDIT_CHILD",
    ];

    /// Every exact `"KATALOG_…"` string literal in the given text.
    fn literals(text: &str, into: &mut BTreeSet<String>) {
        let mut rest = text;
        while let Some(at) = rest.find("\"KATALOG_") {
            let tail = &rest[at + 1..];
            let end = tail
                .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
                .unwrap_or(tail.len());
            if tail[end..].starts_with('"') {
                into.insert(tail[..end].to_owned());
            }
            rest = &tail[end..];
        }
    }

    fn scan(dir: &Path, into: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                scan(&path, into);
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("env_check.rs")
            {
                literals(&std::fs::read_to_string(&path).unwrap(), into);
            }
        }
    }

    #[test]
    fn known_names_match_the_source() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut found = BTreeSet::new();
        scan(&manifest.join("src"), &mut found);
        scan(&manifest.join("../katalog-core/src"), &mut found);
        let missing: Vec<_> = found
            .iter()
            .filter(|n| !KNOWN.contains(&n.as_str()) && !TEST_ONLY.contains(&n.as_str()))
            .collect();
        assert!(
            missing.is_empty(),
            "read in the source but missing in env_check::KNOWN (or TEST_ONLY): {missing:?}"
        );
        let stale: Vec<_> = KNOWN.iter().filter(|k| !found.contains(**k)).collect();
        assert!(
            stale.is_empty(),
            "in env_check::KNOWN but no longer in the source: {stale:?}"
        );
        let misplaced: Vec<_> = ELSEWHERE
            .iter()
            .filter(|(n, _)| found.contains(*n))
            .collect();
        assert!(
            misplaced.is_empty(),
            "read by the server, so not ELSEWHERE: {misplaced:?}"
        );
    }

    #[test]
    fn docker_web_files_only_set_known_names() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docker-web");
        let elsewhere: Vec<&str> = ELSEWHERE.iter().map(|(n, _)| *n).collect();
        for file in ["Dockerfile", "docker-compose.yml"] {
            let text = std::fs::read_to_string(dir.join(file)).unwrap();
            for (at, _) in text.match_indices(PREFIX) {
                let name: String = text[at..]
                    .chars()
                    .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
                    .collect();
                if name == PREFIX {
                    continue; // "KATALOG_*" in a comment
                }
                assert!(
                    KNOWN.contains(&name.as_str()) || elsewhere.contains(&name.as_str()),
                    "{file} names {name}, which the server does not read"
                );
            }
        }
    }
}

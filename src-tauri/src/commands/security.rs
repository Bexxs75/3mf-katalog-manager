use super::runtime_environment::DesktopFeature;
use super::*;
use std::sync::mpsc::Receiver;

const GITHUB_REPO_URL_PREFIX: &str = "https://github.com/Bexxs75/3mf-katalog-manager/";
const DISCORD_INVITE_URL: &str = "https://discord.gg/abfVNfFqu3";

// The frontend passes this URL in (release notes link, Discord/report links go
// through their own dedicated commands), so it's untrusted input as far as this
// command is concerned. Restricting it to our own repo keeps "open external URL"
// from becoming an arbitrary-URL opener for whatever the renderer ends up holding.
fn validate_release_url(url: &str) -> Result<(), String> {
    if url == GITHUB_REPO_URL_PREFIX.trim_end_matches('/')
        || url.starts_with(GITHUB_REPO_URL_PREFIX)
    {
        Ok(())
    } else {
        Err("URL zeigt nicht auf das erwartete GitHub-Repository".to_string())
    }
}

/// Opens a folder in the system file manager.
pub(crate) fn open_external(target: &str, environment: RuntimeEnvironment) -> CmdResult<()> {
    environment.require_desktop(DesktopFeature::ExternalAction)?;
    #[cfg(target_os = "linux")]
    let mut cmd = std::process::Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut cmd = std::process::Command::new("explorer");
    super::external_env::sanitize_external_command(&mut cmd);
    cmd.arg(target).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Program and arguments that open `url` in the default browser. On Windows,
/// `explorer <url>` is unreliable: a tester's explorer opened "Documents"
/// instead of the browser for our form URL with `?…&…`. The URL protocol
/// handler behind `rundll32 url.dll,FileProtocolHandler` goes through the
/// shell's normal "open this link" path and takes the URL as one argument.
fn url_opener(os: &str, url: &str) -> (&'static str, Vec<String>) {
    match os {
        "windows" => (
            "rundll32",
            vec!["url.dll,FileProtocolHandler".to_string(), url.to_string()],
        ),
        "macos" => ("open", vec![url.to_string()]),
        _ => ("xdg-open", vec![url.to_string()]),
    }
}

/// The address to hand to the system, or `None` unless it is an http(s) address.
/// The parser percent-encodes spaces, quotes and control characters. That matters
/// most on Windows: rundll32 and the browser behind it read a raw command line,
/// where a quote in the address could end the argument and start another one.
fn web_address(url: &str) -> Option<String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    reqwest::Url::parse(url).ok().map(String::from)
}

fn spawn_url_opener(url: &str, environment: RuntimeEnvironment) -> CmdResult<Receiver<bool>> {
    environment.require_desktop(DesktopFeature::ExternalAction)?;
    let url = web_address(url).ok_or_else(|| CmdError::coded(ErrorCode::OnlyWebAddresses))?;
    let (program, args) = url_opener(crate::diagnostics::form_url::current_os(), &url);
    let mut cmd = std::process::Command::new(program);
    super::external_env::sanitize_external_command(&mut cmd);
    cmd.args(args).spawn().map(watch_opener).map_err(|e| {
        log::warn!("{program} could not be started: {e}");
        CmdError::coded(ErrorCode::BrowserOpenFailed)
    })
}

/// Opens an http(s) URL in the default browser.
pub(crate) fn open_url(url: &str, environment: RuntimeEnvironment) -> CmdResult<()> {
    spawn_url_opener(url, environment).map(|_| ())
}

/// Reports whether the opener ended successfully. The thread also reaps it when
/// nobody listens: a child without `wait` stays a zombie on Unix.
fn watch_opener(mut child: std::process::Child) -> Receiver<bool> {
    let (done, result) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(child.wait().is_ok_and(|status| status.success()));
    });
    result
}

/// False when the opener gave up within `limit`, for example because no default
/// browser is set. One that is still running counts as opened: `xdg-open` can
/// stay in the foreground for as long as the browser runs.
async fn opener_succeeded(result: Receiver<bool>, limit: std::time::Duration) -> bool {
    tauri::async_runtime::spawn_blocking(move || result.recv_timeout(limit).unwrap_or(true))
        .await
        .unwrap_or(true)
}

/// Opens a model's source link. The address comes from the catalog or an imported
/// file, so it is untrusted; `web_address` lets only web addresses through.
#[tauri::command]
pub async fn open_source_url(
    url: String,
    environment: State<'_, RuntimeEnvironment>,
) -> CmdResult<()> {
    let result = spawn_url_opener(&url, *environment)?;
    // The exit code of rundll32 says nothing about whether the browser opened.
    if cfg!(target_os = "windows")
        || opener_succeeded(result, std::time::Duration::from_secs(5)).await
    {
        Ok(())
    } else {
        Err(CmdError::coded(ErrorCode::BrowserOpenFailed))
    }
}

/// Own version immediately and without network, so the UI doesn't wait on `check_app_update`.
#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Lets the UI say that this is a test version with its own catalog.
#[tauri::command]
pub fn is_preview_build() -> bool {
    cfg!(feature = "preview")
}

/// Lets the UI show an explanation instead of a generic error when a STEP
/// file has no 3D preview in this build.
#[tauri::command]
pub fn has_step_preview() -> bool {
    cfg!(feature = "step-preview")
}

#[tauri::command]
pub fn open_release_url(url: String, environment: State<'_, RuntimeEnvironment>) -> CmdResult<()> {
    environment.require_desktop(DesktopFeature::ExternalAction)?;
    validate_release_url(&url)?;
    open_url(&url, *environment)
}

// No URL from the frontend: the Discord link is static.
#[tauri::command]
pub fn open_discord_invite(environment: State<'_, RuntimeEnvironment>) -> CmdResult<()> {
    environment.require_desktop(DesktopFeature::ExternalAction)?;
    open_url(DISCORD_INVITE_URL, *environment)
}

#[cfg(test)]
mod update_command_tests {
    use super::*;

    #[test]
    fn accepts_the_projects_own_github_release_url() {
        assert!(validate_release_url(
            "https://github.com/Bexxs75/3mf-katalog-manager/releases/tag/v0.7.9"
        )
        .is_ok());
    }

    #[test]
    fn rejects_a_non_https_scheme() {
        assert!(validate_release_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn rejects_a_different_host() {
        assert!(validate_release_url("https://evil.example.com/releases/tag/v9.9.9").is_err());
    }

    #[test]
    fn rejects_a_different_github_repo() {
        assert!(validate_release_url("https://github.com/someone-else/other-repo").is_err());
    }

    #[test]
    fn accepts_the_repo_root_url_with_and_without_trailing_slash() {
        assert!(validate_release_url("https://github.com/Bexxs75/3mf-katalog-manager").is_ok());
        assert!(validate_release_url("https://github.com/Bexxs75/3mf-katalog-manager/").is_ok());
    }
}

#[cfg(test)]
mod url_opener_tests {
    use super::*;

    const FORM: &str =
        "https://3mfkatalog.de/fehler-melden.html?version=0.15.0-10&os=windows&log=1";

    #[test]
    fn windows_uses_the_url_protocol_handler_not_explorer() {
        let (program, args) = url_opener("windows", FORM);
        assert_eq!(program, "rundll32");
        assert_eq!(
            args,
            vec!["url.dll,FileProtocolHandler".to_string(), FORM.to_string()]
        );
    }

    #[test]
    fn macos_and_linux_pass_the_url_unchanged() {
        assert_eq!(url_opener("macos", FORM), ("open", vec![FORM.to_string()]));
        assert_eq!(
            url_opener("linux", FORM),
            ("xdg-open", vec![FORM.to_string()])
        );
    }

    #[test]
    fn only_web_addresses_are_opened_as_urls() {
        assert!(open_url(
            "file:///C:/Windows",
            RuntimeEnvironment { container: false }
        )
        .is_err());
        assert!(open_url("C:\\Users", RuntimeEnvironment { container: false }).is_err());
    }

    #[test]
    fn a_web_address_passes_unchanged_with_path_query_and_fragment() {
        for url in [
            "https://makerworld.com/de/models/1?from=search&x=%C3%A4#profileId-2",
            "http://example.com/modell",
            FORM,
        ] {
            assert_eq!(web_address(url).as_deref(), Some(url));
        }
    }

    #[test]
    fn characters_that_could_split_the_command_line_are_encoded() {
        for url in [
            "https://example.com/a\" --new-window \"b",
            "https://example.com/?q=a\" --x",
            "https://example.com/#a\" --x",
            "https://example.com/a\r\n--x\tb",
            "https://example.com\\a\\b",
        ] {
            let opened = web_address(url).unwrap();
            assert!(opened.starts_with("https://example.com/"), "{opened}");
            assert!(
                !opened.contains(|c: char| c.is_whitespace()
                    || c.is_control()
                    || matches!(c, '"' | '\\')),
                "{opened}"
            );
        }
    }

    #[test]
    fn other_schemes_options_and_broken_addresses_are_refused() {
        for url in [
            "",
            "--help",
            "-a Calculator",
            "example.com",
            "javascript:alert(1)",
            "data:text/html,x",
            "file:///etc/passwd",
            "ms-settings:display",
            "\\\\server\\share",
            "https://",
            "http://a b/",
        ] {
            assert_eq!(web_address(url), None, "{url}");
        }
    }

    #[cfg(unix)]
    fn sh(script: &str) -> std::process::Child {
        std::process::Command::new("sh")
            .args(["-c", script])
            .spawn()
            .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn waiting_for_the_opener_does_not_hold_the_async_worker() {
        let result = watch_opener(sh("sleep 2"));
        let limit = std::time::Duration::from_secs(1);
        let mut waiting = std::pin::pin!(opener_succeeded(result, limit));
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(std::future::Future::poll(waiting.as_mut(), &mut context).is_pending());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_opener_nobody_listens_to_is_still_reaped() {
        let child = sh("exit 0");
        // A zombie keeps its entry until someone waits for it.
        let entry = std::path::PathBuf::from(format!("/proc/{}", child.id()));
        drop(watch_opener(child));
        let gone = (0..1000).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            !entry.exists()
        });
        assert!(gone);
    }

    #[cfg(unix)]
    #[test]
    fn an_opener_that_gives_up_is_a_failure_and_one_still_running_is_not() {
        let run = |script: &str, limit_ms| {
            let result = watch_opener(sh(script));
            let limit = std::time::Duration::from_millis(limit_ms);
            tauri::async_runtime::block_on(opener_succeeded(result, limit))
        };
        assert!(run("exit 0", 10_000));
        assert!(!run("exit 3", 10_000));
        assert!(run("sleep 2; exit 3", 50));
    }
}

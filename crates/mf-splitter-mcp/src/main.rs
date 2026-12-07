//! `mf-splitter-mcp [--bridge-dir <folder>]`: the MCP server the user's MCP client starts. See the
//! crate's README for the client configuration.
use mf_splitter_mcp::{handle_message, AppUpstream, MAX_MESSAGE_BYTES};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: mf-splitter-mcp [--bridge-dir <folder>]\n\
MCP server (stdio) for the 3MF Katalog Manager's splitter. The folder is the one the app shows \
under Settings > AI access (MCP); without it the released app's default folder is used.";

fn bridge_dir() -> Result<PathBuf, String> {
    let mut args = std::env::args_os().skip(1);
    let mut dir = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--bridge-dir") => {
                dir = Some(PathBuf::from(
                    args.next().ok_or("--bridge-dir needs a folder")?,
                ));
            }
            Some("--version") => {
                println!("mf-splitter-mcp {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            Some("--help") | Some("-h") => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            _ => return Err(USAGE.to_string()),
        }
    }
    dir.or_else(|| std::env::var_os("MFK_SPLITTER_BRIDGE_DIR").map(PathBuf::from))
        .or_else(|| splitter_bridge::default_bridge_dir(splitter_bridge::APP_IDENTIFIER))
        .filter(|d| d.is_absolute())
        .ok_or_else(|| "no absolute bridge folder; pass --bridge-dir".to_string())
}

/// Reads one line of at most `max` bytes; a longer line is skipped to its end and reported as
/// `Some(None)`. `None` at the end of input.
fn read_line(input: &mut impl BufRead, max: usize) -> io::Result<Option<Option<String>>> {
    let mut line = Vec::new();
    let mut too_long = false;
    loop {
        let buf = input.fill_buf()?;
        if buf.is_empty() {
            return Ok(if line.is_empty() && !too_long {
                None
            } else if too_long {
                Some(None)
            } else {
                Some(Some(String::from_utf8_lossy(&line).into_owned()))
            });
        }
        let (chunk, done) = match buf.iter().position(|b| *b == b'\n') {
            Some(i) => (&buf[..i], Some(i + 1)),
            None => (buf, None),
        };
        if !too_long {
            if line.len() + chunk.len() > max {
                too_long = true;
                line.clear();
            } else {
                line.extend_from_slice(chunk);
            }
        }
        let used = done.unwrap_or(buf.len());
        input.consume(used);
        if done.is_some() {
            return Ok(Some(if too_long {
                None
            } else {
                Some(String::from_utf8_lossy(&line).into_owned())
            }));
        }
    }
}

fn main() -> ExitCode {
    let dir = match bridge_dir() {
        Ok(dir) => dir,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let mut upstream = AppUpstream::new(dir);
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    while let Ok(Some(line)) = read_line(&mut input, MAX_MESSAGE_BYTES) {
        let answer = match line {
            Some(line) if line.trim().is_empty() => continue,
            Some(line) => handle_message(&mut upstream, &line),
            None => Some(serde_json::json!({
                "jsonrpc": "2.0", "id": null,
                "error": {"code": -32600, "message": "Message too large"}
            })),
        };
        if let Some(answer) = answer {
            let mut out = stdout.lock();
            if writeln!(out, "{answer}")
                .and_then(|()| out.flush())
                .is_err()
            {
                break;
            }
        }
    }
    ExitCode::SUCCESS
}

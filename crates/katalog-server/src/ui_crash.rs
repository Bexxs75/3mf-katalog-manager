//! Browser crash reports (`POST /api/ui-crash`): the web build has no log file, so the page sends
//! the error text of a crashed UI here and it lands in the server log as one `ui_crash` line.

use serde_json::Value;
use std::collections::VecDeque;

pub const ROUTE: &str = "/api/ui-crash";
/// Largest accepted request body.
pub const MAX_BODY: usize = 4096;
/// At most this many reports per sender within `WINDOW_SECONDS`.
pub const MAX_PER_WINDOW: usize = 5;
pub const WINDOW_SECONDS: u64 = 60;
/// Upper bound of tracked senders, so a flood of addresses cannot grow the table without limit.
pub const MAX_SENDERS: usize = 1000;
const MESSAGE_CHARS: usize = 300;
const STACK_CHARS: usize = 1500;

/// Records one report time; false when the sender is over its quota (the time is not recorded then).
pub fn allow(times: &mut VecDeque<u64>, now: u64) -> bool {
    while times.front().is_some_and(|t| now.saturating_sub(*t) >= WINDOW_SECONDS) {
        times.pop_front();
    }
    if times.len() >= MAX_PER_WINDOW {
        return false;
    }
    times.push_back(now);
    true
}

/// One log-safe line fragment: no control characters, paths and URLs reduced to the last segment, cut to `max` chars.
fn clean(text: &str, max: usize) -> String {
    let mut out = String::new();
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            out.push_str(" | ");
        }
        for (j, word) in line.split_whitespace().enumerate() {
            if j > 0 {
                out.push(' ');
            }
            out.push_str(&shorten(word));
        }
    }
    let mut cut: String = out.chars().filter(|c| !c.is_control()).take(max).collect();
    if out.chars().count() > max {
        cut.push('…');
    }
    cut
}

/// `https://host/assets/index-abc.js:1:2)` -> `index-abc.js:1:2)`; the same for `/home/x/y.rs` and `C:\x\y.rs`.
fn shorten(word: &str) -> &str {
    match word.rfind(['/', '\\']) {
        Some(at) if word[at + 1..].chars().any(|c| c.is_alphanumeric()) => &word[at + 1..],
        _ => word,
    }
}

/// The log line for a report body, or None when it is not `{message: string, stack?: string}`.
pub fn line(body: &Value) -> Option<String> {
    let object = body.as_object()?;
    let message = object.get("message")?.as_str()?;
    let stack = match object.get("stack") {
        None | Some(Value::Null) => "",
        Some(v) => v.as_str()?,
    };
    Some(format!("ui_crash message=\"{}\" stack=\"{}\"", clean(message, MESSAGE_CHARS), clean(stack, STACK_CHARS)))
}

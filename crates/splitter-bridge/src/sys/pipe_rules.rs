//! The Windows pipe rules as plain text functions, so they are tested on every platform (the pipe
//! code itself only builds on Windows).

/// Prefix of the bridge's pipe names; the rest is random per switch-on.
pub const PIPE_PREFIX: &str = r"\\.\pipe\mfk-splitter-bridge-";

/// The pipe's security descriptor: a protected DACL (nothing inherited) that first denies every
/// network logon and then allows full access to `user_sid` alone. No other user, no group, not
/// even SYSTEM or the administrators get an entry. Refused (None) for text that is not a SID.
pub fn pipe_sddl(user_sid: &str) -> Option<String> {
    if !is_sid_text(user_sid) {
        return None;
    }
    Some(format!("D:P(D;;GA;;;NU)(A;;GA;;;{user_sid})"))
}

/// `S-1-<authority>-<sub>...`: digits and dashes only, so it cannot widen the descriptor.
pub fn is_sid_text(text: &str) -> bool {
    let mut parts = text.split('-');
    parts.next() == Some("S") && parts.next() == Some("1") && {
        let rest: Vec<&str> = parts.collect();
        rest.len() >= 2
            && rest.len() <= 16
            && rest
                .iter()
                .all(|p| !p.is_empty() && p.len() <= 20 && p.bytes().all(|b| b.is_ascii_digit()))
    }
}

/// A pipe name of this bridge with the random `suffix` (32 lowercase hex digits).
pub fn pipe_name(suffix: &str) -> Option<String> {
    is_pipe_suffix(suffix).then(|| format!("{PIPE_PREFIX}{suffix}"))
}

fn is_pipe_suffix(suffix: &str) -> bool {
    suffix.len() == 32
        && suffix
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `name` (read from the token file) is a pipe name of this bridge: the client opens no
/// other path, so a changed token file cannot send it to a file or a remote share.
pub fn is_bridge_pipe_name(name: &str) -> bool {
    name.strip_prefix(PIPE_PREFIX).is_some_and(is_pipe_suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_descriptor_names_only_the_user_and_denies_the_network() {
        let sddl = pipe_sddl("S-1-5-21-1004336348-1177238915-682003330-1001").unwrap();
        assert_eq!(
            sddl,
            "D:P(D;;GA;;;NU)(A;;GA;;;S-1-5-21-1004336348-1177238915-682003330-1001)"
        );
        // Protected DACL, one deny for network logons first, one allow for the user, nothing else.
        assert!(sddl.starts_with("D:P"));
        assert_eq!(sddl.matches("(A;").count(), 1);
        assert_eq!(sddl.matches("(D;").count(), 1);
        for group in [";;;WD)", ";;;BA)", ";;;SY)", ";;;AU)", ";;;BU)", ";;;IU)"] {
            assert!(!sddl.contains(group));
        }
    }

    #[test]
    fn only_sid_text_goes_into_the_descriptor() {
        for bad in [
            "",
            "S-1",
            "S-1-5",
            "WD",
            "S-1-5-21)(A;;GA;;;WD",
            "S-1-5-21-x",
            "s-1-5-21-1",
            "S-1-5--1",
        ] {
            assert!(pipe_sddl(bad).is_none(), "{bad:?}");
        }
        assert!(is_sid_text("S-1-5-18"));
    }

    #[test]
    fn pipe_names_are_local_and_of_this_bridge_only() {
        let suffix = "0123456789abcdef0123456789abcdef";
        let name = pipe_name(suffix).unwrap();
        assert!(name.starts_with(r"\\.\pipe\"));
        assert!(is_bridge_pipe_name(&name));
        assert!(pipe_name("ABC").is_none());
        for bad in [
            r"\\server\pipe\mfk-splitter-bridge-0123456789abcdef0123456789abcdef",
            r"C:\Users\x\token",
            r"\\.\pipe\mfk-splitter-bridge-0123456789abcdef0123456789abcde",
            r"\\.\pipe\mfk-splitter-bridge-0123456789abcdef0123456789abcdef\..\x",
            r"\\.\pipe\other",
        ] {
            assert!(!is_bridge_pipe_name(bad), "{bad:?}");
        }
    }
}

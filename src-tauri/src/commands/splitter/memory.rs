//! How much memory the computer has free for the engine, so the window can warn before a cut that
//! would most likely run out of it. Read from the system without an extra dependency, so only
//! where the system offers it as plain text (Linux); elsewhere the answer is "unknown".

/// Bytes the system could hand out without swapping (`MemAvailable` of `/proc/meminfo`).
pub(crate) fn available_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|text| parse_meminfo(&text))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// `MemAvailable` of a `/proc/meminfo` text, in bytes. Kernels before 3.14 lack the line.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_meminfo(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let mut words = line["MemAvailable:".len()..].split_whitespace();
    let value: u64 = words.next()?.parse().ok()?;
    match words.next() {
        Some("kB") => value.checked_mul(1024),
        None => Some(value),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_available_memory_in_bytes() {
        let text = "MemTotal:       65848536 kB\nMemFree:        13000000 kB\nMemAvailable:   49283916 kB\nBuffers:  1 kB\n";
        assert_eq!(parse_meminfo(text), Some(49_283_916 * 1024));
        assert_eq!(parse_meminfo("MemTotal: 1 kB\n"), None);
        assert_eq!(parse_meminfo("MemAvailable: lots kB\n"), None);
        assert_eq!(parse_meminfo("MemAvailable: 5 MB\n"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_computer_reports_some_memory() {
        assert!(available_bytes().is_some_and(|b| b > 0));
    }
}

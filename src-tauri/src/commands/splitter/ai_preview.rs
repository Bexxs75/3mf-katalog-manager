//! The picture of the splitter's 3D view for the AI: what a reply from the window must look like
//! before it goes on, and the desk that matches requests to replies.
//!
//! The window answers with a base64 PNG, which is untrusted input. Only a plain PNG of at most
//! [`MAX_EDGE_PX`] per edge and [`MAX_PNG_BYTES`] passes; everything else (text chunks, trailing
//! bytes, a wrong checksum, an unknown critical chunk) is refused or, for ancillary chunks,
//! stripped, so no metadata of the window's engine goes to the AI. Each request has its own
//! unguessable id; a reply is taken once and only while its request waits, so an old or repeated
//! picture is never handed out.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use splitter_session::{random_token, Owner};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;

/// Longest edge of the picture, px.
pub(super) const MAX_EDGE_PX: u32 = 512;
/// Largest PNG, bytes.
pub(super) const MAX_PNG_BYTES: usize = 1024 * 1024;
/// How long a request waits for the window.
pub(super) const REPLY_WAIT: Duration = Duration::from_secs(5);
/// Least time between two pictures for one connection, ms.
pub(super) const MIN_GAP_MS: u64 = 2_000;
/// Requests waiting for the window at the same time (one per connection and a little room).
const MAX_PENDING: usize = 4;

/// A picture that passed the checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Picture {
    pub png_base64: String,
    pub width: u32,
    pub height: u32,
}

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for part in parts {
        for byte in *part {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
    }
    !crc
}

/// The PNG with only its picture chunks (header, palette, transparency, data, end), or `None`
/// when it is not a plain PNG within the limits.
fn clean_png(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if bytes.len() > MAX_PNG_BYTES || !bytes.starts_with(&SIGNATURE) {
        return None;
    }
    let mut out = SIGNATURE.to_vec();
    let mut pos = SIGNATURE.len();
    let (mut width, mut height) = (0u32, 0u32);
    let (mut first, mut data, mut ended) = (true, false, false);
    while pos < bytes.len() {
        if ended {
            return None; // Bytes after the end chunk.
        }
        let header = bytes.get(pos..pos + 8)?;
        let length = u32::from_be_bytes(header[..4].try_into().ok()?) as usize;
        let kind: [u8; 4] = header[4..8].try_into().ok()?;
        let body = bytes.get(pos + 8..pos + 8usize.checked_add(length)?)?;
        let crc_at = pos + 8 + length;
        let crc = u32::from_be_bytes(bytes.get(crc_at..crc_at + 4)?.try_into().ok()?);
        if crc != crc32(&[&kind, body]) {
            return None;
        }
        if first {
            // The header: size, and only the plain forms of the remaining fields.
            if &kind != b"IHDR" || length != 13 {
                return None;
            }
            width = u32::from_be_bytes(body[0..4].try_into().ok()?);
            height = u32::from_be_bytes(body[4..8].try_into().ok()?);
            let plain = matches!(body[9], 0 | 2 | 3 | 4 | 6)
                && body[10] == 0
                && body[11] == 0
                && body[12] <= 1;
            if !plain || !(1..=MAX_EDGE_PX).contains(&width) || !(1..=MAX_EDGE_PX).contains(&height)
            {
                return None;
            }
            first = false;
        }
        match &kind {
            b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" | b"IEND" => {
                if &kind == b"IHDR" && pos != SIGNATURE.len() {
                    return None;
                }
                data |= &kind == b"IDAT";
                ended = &kind == b"IEND";
                out.extend_from_slice(&bytes[pos..crc_at + 4]);
            }
            // An ancillary chunk (lower-case first letter) is dropped; an unknown critical one
            // means this is not a picture to hand on.
            other if other[0].is_ascii_lowercase() => {}
            _ => return None,
        }
        pos = crc_at + 4;
    }
    (ended && data).then_some((out, width, height))
}

/// The window's base64 text as a checked picture; `None` for anything that is not one.
pub(super) fn check_reply(base64_text: &str) -> Option<Picture> {
    // Longer than the largest allowed PNG in base64 (plus padding): not even decoded.
    if base64_text.len() > MAX_PNG_BYTES / 3 * 4 + 8 {
        return None;
    }
    let bytes = STANDARD.decode(base64_text.as_bytes()).ok()?;
    let (clean, width, height) = clean_png(&bytes)?;
    Some(Picture {
        png_base64: STANDARD.encode(clean),
        width,
        height,
    })
}

/// Matches the requests sent to the window with the replies, and keeps the rate per connection.
#[derive(Default)]
pub(super) struct PreviewDesk {
    pending: Mutex<HashMap<String, Sender<Option<Picture>>>>,
    last: Mutex<HashMap<Owner, u64>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl PreviewDesk {
    /// Whether `owner` may ask now; if so the time is noted. One picture per [`MIN_GAP_MS`].
    pub(super) fn allow(&self, owner: Owner, now_ms: u64) -> bool {
        let mut last = lock(&self.last);
        last.retain(|_, at| now_ms.saturating_sub(*at) < MIN_GAP_MS);
        if last.contains_key(&owner) {
            return false;
        }
        last.insert(owner, now_ms);
        true
    }

    /// A new request: its id and where the reply arrives. `None` when too many wait already.
    pub(super) fn open(&self) -> Option<(String, Receiver<Option<Picture>>)> {
        let id = random_token().ok()?;
        let (tx, rx) = channel();
        let mut pending = lock(&self.pending);
        if pending.len() >= MAX_PENDING {
            return None;
        }
        pending.insert(id.clone(), tx);
        Some((id, rx))
    }

    /// The window's reply (`None`: it cannot show a picture). Unknown, late or repeated ids are
    /// ignored; the text is checked here, so a refused picture never leaves this function.
    pub(super) fn reply(&self, id: &str, base64_text: Option<&str>) {
        let sender = lock(&self.pending).remove(id);
        if let Some(sender) = sender {
            let _ = sender.send(base64_text.and_then(check_reply));
        }
    }

    /// The request is over (answered, timed out or failed): a late reply finds nothing.
    pub(super) fn close(&self, id: &str) {
        lock(&self.pending).remove(id);
    }

    /// Access ended: nobody waits for an answer any more.
    pub(super) fn clear(&self) {
        lock(&self.pending).clear();
        lock(&self.last).clear();
    }

    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        lock(&self.pending).len()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = (body.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out.extend_from_slice(&crc32(&[kind, body]).to_be_bytes());
        out
    }

    fn header(width: u32, height: u32) -> Vec<u8> {
        let mut body = width.to_be_bytes().to_vec();
        body.extend_from_slice(&height.to_be_bytes());
        body.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(b"IHDR", &body)
    }

    /// A PNG with the given chunks between the signature and the end chunk.
    pub(crate) fn png(width: u32, height: u32, extra: &[Vec<u8>], data: &[u8]) -> Vec<u8> {
        let mut out = SIGNATURE.to_vec();
        out.extend(header(width, height));
        for c in extra {
            out.extend_from_slice(c);
        }
        out.extend(chunk(b"IDAT", data));
        out.extend(chunk(b"IEND", &[]));
        out
    }

    pub(crate) fn b64(bytes: &[u8]) -> String {
        STANDARD.encode(bytes)
    }

    #[test]
    fn the_checksum_is_the_png_one() {
        // The well-known checksum of the end chunk of every PNG.
        assert_eq!(crc32(&[b"IEND"]), 0xAE42_6082);
    }

    #[test]
    fn a_plain_png_passes_with_its_size() {
        let reply = b64(&png(512, 300, &[], &[1, 2, 3]));
        let picture = check_reply(&reply).unwrap();
        assert_eq!((picture.width, picture.height), (512, 300));
        assert_eq!(picture.png_base64, reply);
    }

    #[test]
    fn text_chunks_and_other_metadata_are_stripped() {
        let text = chunk(b"tEXt", b"Author\0someone at /home/someone/model.3mf");
        let exif = chunk(b"eXIf", b"MM\0*");
        let clean = png(64, 64, &[], &[9, 9]);
        let dirty = png(64, 64, &[text, exif], &[9, 9]);
        assert_ne!(dirty, clean);
        let picture = check_reply(&b64(&dirty)).unwrap();
        assert_eq!(picture.png_base64, b64(&clean));
        let decoded = STANDARD.decode(&picture.png_base64).unwrap();
        assert!(!decoded.windows(4).any(|w| w == b"tEXt" || w == b"eXIf"));
    }

    #[test]
    fn replies_that_are_not_a_plain_png_within_the_limits_are_refused() {
        let good = png(100, 100, &[], &[1]);
        let mut wrong_checksum = good.clone();
        let at = wrong_checksum.len() - 1;
        wrong_checksum[at] ^= 1; // the end chunk's checksum
        let mut trailing = good.clone();
        trailing.extend_from_slice(b"extra");
        let mut critical = png(100, 100, &[chunk(b"ABCD", &[1])], &[1]);
        critical.shrink_to_fit();
        let no_data = {
            let mut out = SIGNATURE.to_vec();
            out.extend(header(10, 10));
            out.extend(chunk(b"IEND", &[]));
            out
        };
        let cases: Vec<(&str, String)> = vec![
            ("not base64", "not base64 at all!!".into()),
            (
                "a data url",
                format!("data:image/png;base64,{}", b64(&good)),
            ),
            ("empty", String::new()),
            ("not a png", b64(b"GIF89a....")),
            ("truncated", b64(&good[..good.len() - 7])),
            ("wrong checksum", b64(&wrong_checksum)),
            ("bytes after the end", b64(&trailing)),
            ("unknown critical chunk", b64(&critical)),
            ("no picture data", b64(&no_data)),
            ("too wide", b64(&png(513, 100, &[], &[1]))),
            ("too high", b64(&png(100, 513, &[], &[1]))),
            ("empty picture", b64(&png(0, 10, &[], &[1]))),
            (
                "over a MiB",
                b64(&png(100, 100, &[], &vec![7u8; MAX_PNG_BYTES])),
            ),
            ("far over a MiB as text", "A".repeat(MAX_PNG_BYTES * 2)),
        ];
        for (name, reply) in cases {
            assert_eq!(check_reply(&reply), None, "{name}");
        }
    }

    #[test]
    fn a_connection_gets_one_picture_per_two_seconds() {
        let desk = PreviewDesk::default();
        let (a, b) = (Owner::Bridge(1), Owner::Bridge(2));
        assert!(desk.allow(a, 10_000));
        assert!(!desk.allow(a, 11_999));
        assert!(desk.allow(b, 11_999), "another connection has its own rate");
        assert!(desk.allow(a, 12_000));
    }

    #[test]
    fn a_reply_is_taken_once_and_only_while_its_request_waits() {
        let desk = PreviewDesk::default();
        let reply = b64(&png(8, 8, &[], &[1]));
        let (id, rx) = desk.open().unwrap();
        desk.reply("not-an-id", Some(&reply));
        assert!(rx.try_recv().is_err(), "an unknown id answers nothing");
        desk.reply(&id, Some(&reply));
        assert!(rx.try_recv().unwrap().is_some());
        desk.reply(&id, Some(&reply));
        assert!(
            rx.try_recv().is_err(),
            "a second reply to the same id is ignored"
        );
        let (late, rx) = desk.open().unwrap();
        desk.close(&late);
        desk.reply(&late, Some(&reply));
        assert!(
            rx.try_recv().is_err(),
            "a reply after the request ended is ignored"
        );
        assert_eq!(desk.waiting(), 0);
        // A refused or empty reply arrives as nothing.
        let (id, rx) = desk.open().unwrap();
        desk.reply(&id, Some("garbage"));
        assert_eq!(rx.try_recv().unwrap(), None);
        let (id, rx) = desk.open().unwrap();
        desk.reply(&id, None);
        assert_eq!(rx.try_recv().unwrap(), None);
    }

    #[test]
    fn only_a_few_requests_wait_at_once() {
        let desk = PreviewDesk::default();
        let held: Vec<_> = (0..MAX_PENDING).map(|_| desk.open().unwrap()).collect();
        assert!(desk.open().is_none());
        desk.clear();
        assert_eq!(desk.waiting(), 0);
        drop(held);
    }
}

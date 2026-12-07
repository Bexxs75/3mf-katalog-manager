//! Frames: a 4-byte big-endian length, then that many bytes of UTF-8 JSON. The length is checked
//! against the limit before anything is allocated, so an oversized frame costs nothing but the
//! connection.
use std::io::{self, Read, Write};

#[derive(Debug)]
pub enum FrameError {
    /// The peer closed the connection between frames.
    Closed,
    /// The announced length is over the limit (the frame was not read).
    TooLarge,
    Io(io::ErrorKind),
}

impl From<io::Error> for FrameError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.kind())
    }
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Closed => f.write_str("connection closed"),
            Self::TooLarge => f.write_str("frame too large"),
            Self::Io(kind) => write!(f, "i/o error ({kind:?})"),
        }
    }
}

impl std::error::Error for FrameError {}

/// Reads one frame of at most `max` bytes.
pub fn read_frame(reader: &mut impl Read, max: usize) -> Result<Vec<u8>, FrameError> {
    let mut head = [0u8; 4];
    let mut got = 0;
    while got < head.len() {
        match reader.read(&mut head[got..]) {
            Ok(0) if got == 0 => return Err(FrameError::Closed),
            Ok(0) => return Err(FrameError::Io(io::ErrorKind::UnexpectedEof)),
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    let len = usize::try_from(u32::from_be_bytes(head)).unwrap_or(usize::MAX);
    if len > max {
        return Err(FrameError::TooLarge);
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    Ok(body)
}

/// Writes one frame. Refuses a body over `max` bytes without writing anything.
pub fn write_frame(writer: &mut impl Write, body: &[u8], max: usize) -> Result<(), FrameError> {
    if body.len() > max {
        return Err(FrameError::TooLarge);
    }
    let len = u32::try_from(body.len()).map_err(|_| FrameError::TooLarge)?;
    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(body);
    writer.write_all(&frame)?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip_and_oversized_ones_are_refused_unread() {
        let mut wire = Vec::new();
        write_frame(&mut wire, b"{\"a\":1}", 64).unwrap();
        write_frame(&mut wire, b"", 64).unwrap();
        let mut r = wire.as_slice();
        assert_eq!(read_frame(&mut r, 64).unwrap(), b"{\"a\":1}");
        assert_eq!(read_frame(&mut r, 64).unwrap(), b"");
        assert!(matches!(read_frame(&mut r, 64), Err(FrameError::Closed)));

        let mut big = Vec::new();
        big.extend_from_slice(&u32::MAX.to_be_bytes());
        assert!(matches!(
            read_frame(&mut big.as_slice(), 1024),
            Err(FrameError::TooLarge)
        ));
        assert!(matches!(
            write_frame(&mut Vec::new(), &[0; 65], 64),
            Err(FrameError::TooLarge)
        ));
        let cut = [0u8, 0];
        assert!(matches!(
            read_frame(&mut cut.as_slice(), 64),
            Err(FrameError::Io(io::ErrorKind::UnexpectedEof))
        ));
    }
}

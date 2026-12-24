use std::fmt;

#[derive(Debug)]
pub enum ObjError {
    Io(std::io::Error),
    Parse(String),
    TooLarge,
}

impl fmt::Display for ObjError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ObjError::TooLarge => write!(f, "model has too many triangles or vertices"),
            ObjError::Io(e) => write!(f, "I/O error: {e}"),
            ObjError::Parse(msg) => write!(f, "OBJ parse error: {msg}"),
        }
    }
}

impl std::error::Error for ObjError {}

impl From<std::io::Error> for ObjError {
    fn from(e: std::io::Error) -> Self {
        ObjError::Io(e)
    }
}

#[test]
fn too_large_message_applies_to_import_and_preview() {
    assert_eq!(
        ObjError::TooLarge.to_string(),
        "model has too many triangles or vertices"
    );
}

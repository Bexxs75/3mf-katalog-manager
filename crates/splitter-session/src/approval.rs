//! What an approval binds. When the user approves a proposal in the app, an [`ApprovalBinding`]
//! freezes everything the run will use: the content of the input files (SHA-256 and length), the
//! fully resolved printer spec, the chosen objects, the connector inputs, the normalised
//! parameters and the catalog generation. Right before the run,
//! [`ApprovalBinding::verify_before_run`] compares all of it with what the run is about to do and
//! with the current state; any difference refuses the run, and the user has to approve again.
//!
//! The binding keeps the input paths to check the files again, but never shows them: its `Debug`
//! output and its errors carry no path and no value.
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalError {
    Expired,
    /// The catalog generation moved on (reset, restore, another catalog).
    CatalogChanged,
    ModelChanged,
    PrinterChanged,
    ObjectsChanged,
    ConnectorsChanged,
    ParamsChanged,
    /// An input file has other content (or length) than when it was approved.
    InputChanged,
    /// An input file cannot be read (gone, no permission) or the copy could not be written.
    InputUnreadable,
}

impl std::fmt::Display for ApprovalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Expired => "approval expired",
            Self::CatalogChanged => "catalog changed since approval",
            Self::ModelChanged => "model changed since approval",
            Self::PrinterChanged => "printer changed since approval",
            Self::ObjectsChanged => "objects changed since approval",
            Self::ConnectorsChanged => "connectors changed since approval",
            Self::ParamsChanged => "parameters changed since approval",
            Self::InputChanged => "input changed since approval",
            Self::InputUnreadable => "input unreadable",
        })
    }
}

impl std::error::Error for ApprovalError {}

#[derive(Clone, PartialEq, Eq)]
struct FileDigest {
    path: PathBuf,
    len: u64,
    sha256: [u8; 32],
}

/// The content of the input files at approval time.
#[derive(Clone, PartialEq, Eq)]
pub struct InputSnapshot {
    files: Vec<FileDigest>,
}

impl std::fmt::Debug for InputSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputSnapshot")
            .field("files", &self.files.len())
            .finish_non_exhaustive()
    }
}

/// Reads `reader` to the end, hashing it and, with `copy`, writing it there as well.
fn hash_stream(
    mut reader: impl Read,
    mut copy: Option<&mut dyn Write>,
) -> std::io::Result<(u64, [u8; 32])> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut len = 0u64;
    loop {
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        hasher.update(&buffer[..n]);
        if let Some(out) = copy.as_mut() {
            out.write_all(&buffer[..n])?;
        }
        len += n as u64;
    }
    if let Some(out) = copy.as_mut() {
        out.flush()?;
    }
    Ok((len, hasher.finalize().into()))
}

fn digest_file(path: &Path) -> Result<(u64, [u8; 32]), ApprovalError> {
    let file = std::fs::File::open(path).map_err(|_| ApprovalError::InputUnreadable)?;
    hash_stream(file, None).map_err(|_| ApprovalError::InputUnreadable)
}

impl InputSnapshot {
    /// Hashes the files the run will read.
    pub fn capture(paths: &[PathBuf]) -> Result<Self, ApprovalError> {
        let files = paths
            .iter()
            .map(|path| {
                let (len, sha256) = digest_file(path)?;
                Ok(FileDigest {
                    path: path.clone(),
                    len,
                    sha256,
                })
            })
            .collect::<Result<_, ApprovalError>>()?;
        Ok(Self { files })
    }

    /// Reads every file again and compares it with the snapshot.
    pub fn verify(&self) -> Result<(), ApprovalError> {
        for file in &self.files {
            let (len, sha256) = digest_file(&file.path)?;
            if len != file.len || sha256 != file.sha256 {
                return Err(ApprovalError::InputChanged);
            }
        }
        Ok(())
    }

    /// Copies every file into `dest_dir` (as `input-<n>` plus the original extension), hashing
    /// the bytes while they are copied, and returns the copies. The run then reads these copies,
    /// so a change of the original after this check cannot reach the run. A copy whose bytes do
    /// not match the snapshot is deleted again and the run refused.
    pub fn materialize(&self, dest_dir: &Path) -> Result<Vec<PathBuf>, ApprovalError> {
        let mut copies = Vec::with_capacity(self.files.len());
        for (n, file) in self.files.iter().enumerate() {
            let name = match file.path.extension().and_then(|e| e.to_str()) {
                Some(ext) if ext.chars().all(|c| c.is_ascii_alphanumeric()) => {
                    format!("input-{n}.{ext}")
                }
                _ => format!("input-{n}"),
            };
            let target = dest_dir.join(name);
            let result = (|| {
                let source =
                    std::fs::File::open(&file.path).map_err(|_| ApprovalError::InputUnreadable)?;
                let mut out = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&target)
                    .map_err(|_| ApprovalError::InputUnreadable)?;
                let (len, sha256) = hash_stream(source, Some(&mut out))
                    .map_err(|_| ApprovalError::InputUnreadable)?;
                if len != file.len || sha256 != file.sha256 {
                    return Err(ApprovalError::InputChanged);
                }
                Ok(())
            })();
            if let Err(e) = result {
                let _ = std::fs::remove_file(&target);
                for copy in &copies {
                    let _ = std::fs::remove_file(copy);
                }
                return Err(e);
            }
            copies.push(target);
        }
        Ok(copies)
    }
}

/// What a run is about to do, built by the executor from the approved proposal.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRequest {
    /// Catalog id of the model.
    pub model: i64,
    /// Chosen objects (figures) of the model; order and repeats do not matter.
    pub objects: Vec<u32>,
    /// Connector inputs (parts and cut-face pairs of the run the connectors go on), if any.
    pub connectors: Option<Value>,
    /// The engine parameters as checked and normalised, without paths.
    pub params: Value,
}

/// The state the run would meet now.
#[derive(Debug, Clone, Copy)]
pub struct ApprovalContext<'a> {
    pub generation: u64,
    pub now_ms: u64,
    /// The printer spec as it resolves now (none: the run uses no printer, or it is gone).
    pub printer: Option<&'a Value>,
}

/// Everything an approval stands for, frozen.
#[derive(Clone, PartialEq)]
pub struct ApprovalBinding {
    model: i64,
    input: InputSnapshot,
    printer: Option<Value>,
    objects: Vec<u32>,
    connectors: Option<Value>,
    params: Value,
    generation: u64,
    approved_at_ms: u64,
    valid_for_ms: u64,
}

impl std::fmt::Debug for ApprovalBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApprovalBinding")
            .field("generation", &self.generation)
            .field("files", &self.input.files.len())
            .field("digest", &crate::hex(&self.digest()))
            .finish_non_exhaustive()
    }
}

fn sorted_objects(objects: &[u32]) -> Vec<u32> {
    let mut objects = objects.to_vec();
    objects.sort_unstable();
    objects.dedup();
    objects
}

impl ApprovalBinding {
    /// Binds `request` as approved at `now_ms` for `valid_for_ms`, with the input `snapshot`, the
    /// fully resolved `printer` spec and the catalog `generation` of that moment.
    pub fn new(
        request: &RunRequest,
        input: InputSnapshot,
        printer: Option<&Value>,
        generation: u64,
        now_ms: u64,
        valid_for_ms: u64,
    ) -> Self {
        Self {
            model: request.model,
            input,
            printer: printer.map(canonical),
            objects: sorted_objects(&request.objects),
            connectors: request.connectors.as_ref().map(canonical),
            params: canonical(&request.params),
            generation,
            approved_at_ms: now_ms,
            valid_for_ms,
        }
    }

    pub fn model(&self) -> i64 {
        self.model
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    /// The printer spec as approved (the run uses this one, not a newer state).
    pub fn printer(&self) -> Option<&Value> {
        self.printer.as_ref()
    }
    pub fn input(&self) -> &InputSnapshot {
        &self.input
    }

    /// A fingerprint of everything bound (SHA-256), for logs and for telling two approvals apart.
    /// It is a hash; it reveals no path or value.
    pub fn digest(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        let text = serde_json::json!({
            "model": self.model,
            "printer": self.printer,
            "objects": self.objects,
            "connectors": self.connectors,
            "params": self.params,
            "generation": self.generation,
            "files": self.input.files.iter().map(|f| {
                serde_json::json!([f.len, crate::hex(&f.sha256)])
            }).collect::<Vec<_>>(),
        });
        hasher.update(canonical(&text).to_string().as_bytes());
        for file in &self.input.files {
            hasher.update(file.path.to_string_lossy().as_bytes());
            hasher.update([0]);
        }
        hasher.finalize().into()
    }

    /// The checks that need no file access, cheapest first.
    fn check_fields(
        &self,
        request: &RunRequest,
        context: &ApprovalContext<'_>,
    ) -> Result<(), ApprovalError> {
        if context.now_ms < self.approved_at_ms
            || context.now_ms - self.approved_at_ms >= self.valid_for_ms
        {
            return Err(ApprovalError::Expired);
        }
        if context.generation != self.generation {
            return Err(ApprovalError::CatalogChanged);
        }
        if request.model != self.model {
            return Err(ApprovalError::ModelChanged);
        }
        if sorted_objects(&request.objects) != self.objects {
            return Err(ApprovalError::ObjectsChanged);
        }
        if request.connectors.as_ref().map(canonical) != self.connectors {
            return Err(ApprovalError::ConnectorsChanged);
        }
        if canonical(&request.params) != self.params {
            return Err(ApprovalError::ParamsChanged);
        }
        if context.printer.map(canonical) != self.printer {
            return Err(ApprovalError::PrinterChanged);
        }
        Ok(())
    }

    /// Refuses the run unless it does exactly what was approved, in the state it was approved
    /// in: not expired, same catalog generation, same model, objects, connector inputs and
    /// parameters, the printer resolving to the same spec, and the input files unchanged (read
    /// and hashed again now).
    pub fn verify_before_run(
        &self,
        request: &RunRequest,
        context: &ApprovalContext<'_>,
    ) -> Result<(), ApprovalError> {
        self.check_fields(request, context)?;
        self.input.verify()
    }

    /// [`Self::verify_before_run`], but the input is checked while it is copied into `dest_dir`;
    /// the run reads the returned copies, so nothing can change between check and read.
    pub fn verify_and_materialize(
        &self,
        request: &RunRequest,
        context: &ApprovalContext<'_>,
        dest_dir: &Path,
    ) -> Result<Vec<PathBuf>, ApprovalError> {
        self.check_fields(request, context)?;
        self.input.materialize(dest_dir)
    }
}

/// `value` in one canonical form: object keys sorted, integral numbers as integers (so `2` and
/// `2.0` are the same parameter), `-0` as `0`. JSON cannot hold NaN or infinities.
pub fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = Map::new();
            for key in keys {
                out.insert(key.clone(), canonical(&map[key]));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        Value::Number(n) => Value::Number(canonical_number(n)),
        other => other.clone(),
    }
}

fn canonical_number(n: &Number) -> Number {
    if n.is_i64() || n.is_u64() {
        return n.clone();
    }
    match n.as_f64() {
        // Matches -0.0 too (float patterns compare by value).
        Some(0.0) => Number::from(0),
        Some(x) if x.fract() == 0.0 && x.abs() < 9_007_199_254_740_992.0 => Number::from(x as i64),
        _ => n.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "splitter-session-{name}-{}",
                crate::random_token().unwrap()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn request() -> RunRequest {
        RunRequest {
            model: 7,
            objects: vec![3, 1],
            connectors: Some(json!({"pairs": [[0, 1]], "shape": "cylinder"})),
            params: json!({"planes": [{"origin": [0.0, 0, 5.5], "normal": [0, 0, 1.0]}], "cap": true}),
        }
    }

    fn printer() -> Value {
        json!({"name": "P", "bed": {"shape": "rect", "width": 256, "depth": 256}, "height": 256,
            "margin": 2, "keepOuts": [{"x": 0, "y": 0, "w": 10, "d": 10}]})
    }

    fn bound(dir: &Dir) -> (ApprovalBinding, PathBuf) {
        let file = dir.0.join("model.3mf");
        std::fs::write(&file, b"model bytes").unwrap();
        let snapshot = InputSnapshot::capture(std::slice::from_ref(&file)).unwrap();
        let p = printer();
        (
            ApprovalBinding::new(&request(), snapshot, Some(&p), 4, 1_000, 60_000),
            file,
        )
    }

    fn context(printer: &Value) -> ApprovalContext<'_> {
        ApprovalContext {
            generation: 4,
            now_ms: 2_000,
            printer: Some(printer),
        }
    }

    #[test]
    fn the_approved_run_passes_also_with_reordered_keys_and_objects() {
        let dir = Dir::new("ok");
        let (binding, _) = bound(&dir);
        let mut same = request();
        same.objects = vec![1, 3, 3];
        same.params =
            json!({"cap": true, "planes": [{"normal": [0, 0, 1], "origin": [-0.0, 0, 5.5]}]});
        let p = printer();
        assert_eq!(binding.verify_before_run(&same, &context(&p)), Ok(()));
    }

    #[test]
    fn every_bound_part_refuses_the_run_when_it_changed() {
        let dir = Dir::new("changes");
        let (binding, file) = bound(&dir);
        let p = printer();
        let ctx = context(&p);
        let changed = |f: &dyn Fn(&mut RunRequest)| {
            let mut r = request();
            f(&mut r);
            binding.verify_before_run(&r, &ctx)
        };
        assert_eq!(changed(&|r| r.model = 8), Err(ApprovalError::ModelChanged));
        assert_eq!(
            changed(&|r| r.objects = vec![1]),
            Err(ApprovalError::ObjectsChanged)
        );
        assert_eq!(
            changed(&|r| r.connectors = None),
            Err(ApprovalError::ConnectorsChanged)
        );
        assert_eq!(
            changed(&|r| r.params["cap"] = json!(false)),
            Err(ApprovalError::ParamsChanged)
        );
        let mut other_printer = printer();
        other_printer["keepOuts"] = json!([]);
        assert_eq!(
            binding.verify_before_run(&request(), &context(&other_printer)),
            Err(ApprovalError::PrinterChanged),
            "a changed keep-out zone is another printer"
        );
        let no_printer = ApprovalContext {
            printer: None,
            ..ctx
        };
        assert_eq!(
            binding.verify_before_run(&request(), &no_printer),
            Err(ApprovalError::PrinterChanged)
        );
        let later = ApprovalContext {
            generation: 5,
            ..ctx
        };
        assert_eq!(
            binding.verify_before_run(&request(), &later),
            Err(ApprovalError::CatalogChanged)
        );
        let expired = ApprovalContext {
            now_ms: 61_000,
            ..ctx
        };
        assert_eq!(
            binding.verify_before_run(&request(), &expired),
            Err(ApprovalError::Expired)
        );
        // Same length, other content: the hash finds it.
        std::fs::write(&file, b"model bytez").unwrap();
        assert_eq!(
            binding.verify_before_run(&request(), &ctx),
            Err(ApprovalError::InputChanged)
        );
        std::fs::remove_file(&file).unwrap();
        assert_eq!(
            binding.verify_before_run(&request(), &ctx),
            Err(ApprovalError::InputUnreadable)
        );
    }

    #[test]
    fn materialize_copies_the_checked_bytes_and_refuses_changed_input() {
        let dir = Dir::new("copy");
        let (binding, file) = bound(&dir);
        let p = printer();
        let out = dir.0.join("run");
        std::fs::create_dir_all(&out).unwrap();
        let copies = binding
            .verify_and_materialize(&request(), &context(&p), &out)
            .unwrap();
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read(&copies[0]).unwrap(), b"model bytes");
        assert!(copies[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".3mf"));
        let out2 = dir.0.join("run2");
        std::fs::create_dir_all(&out2).unwrap();
        std::fs::write(&file, b"changed!!!!").unwrap();
        assert_eq!(
            binding.verify_and_materialize(&request(), &context(&p), &out2),
            Err(ApprovalError::InputChanged)
        );
        assert_eq!(
            std::fs::read_dir(&out2).unwrap().count(),
            0,
            "no copy is left behind"
        );
    }

    #[test]
    fn debug_output_and_errors_name_no_path() {
        let dir = Dir::new("debug");
        let (binding, _) = bound(&dir);
        let text = format!("{binding:?}");
        assert!(!text.contains(&*dir.0.to_string_lossy()));
        assert!(!text.contains("model.3mf"));
        assert_eq!(binding.digest(), binding.clone().digest());
        assert_eq!(
            ApprovalError::InputChanged.to_string(),
            "input changed since approval"
        );
    }

    #[test]
    fn canonical_form() {
        assert_eq!(
            canonical(&json!({"b": 2.0, "a": [-0.0, 1.5]})),
            json!({"a": [0, 1.5], "b": 2})
        );
        assert_eq!(canonical(&json!(1e300)), json!(1e300));
    }
}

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
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Longest a copy or fingerprint of a job's input may take before it is given up.
pub const COPY_TIME_LIMIT: Duration = Duration::from_secs(10 * 60);

/// Bounds of reading input files (fingerprinting and copying them, SEC-002): at most `max_bytes`
/// per file, counted as actually read (a sparse or growing file cannot slip past its size), until
/// `deadline` and while `cancel` is not set. Checked between chunks of 256 KiB.
#[derive(Debug, Clone, Copy)]
pub struct CopyLimits<'a> {
    pub max_bytes: u64,
    pub deadline: Option<Instant>,
    pub cancel: Option<&'a AtomicBool>,
}

impl Default for CopyLimits<'_> {
    /// The engine's own input limit ([`splitter_protocol::DEFAULT_MAX_FILE_BYTES`]): a file the
    /// engine would refuse anyway is not copied either. No deadline, no cancel.
    fn default() -> Self {
        Self {
            max_bytes: splitter_protocol::DEFAULT_MAX_FILE_BYTES,
            deadline: None,
            cancel: None,
        }
    }
}

impl<'a> CopyLimits<'a> {
    /// The engine's input limit, [`COPY_TIME_LIMIT`] from now and the job's `cancel` flag.
    pub fn for_job(cancel: &'a AtomicBool) -> Self {
        Self {
            deadline: Instant::now().checked_add(COPY_TIME_LIMIT),
            cancel: Some(cancel),
            ..Self::default()
        }
    }

    /// Refuses when the job was cancelled or the time is up.
    fn check(&self) -> Result<(), ApprovalError> {
        if self.cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            return Err(ApprovalError::Cancelled);
        }
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(ApprovalError::TimedOut);
        }
        Ok(())
    }
}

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
    /// An input file cannot be read (gone, no permission) or the copy could not be written (for
    /// example because a file of that name is already there; it is left as it is).
    InputUnreadable,
    /// The run would write somewhere else than the approval allows: another destination, or a
    /// folder that is not a fresh, empty folder of the app below the approved root.
    OutputChanged,
    /// An input file is larger than the engine reads ([`CopyLimits::max_bytes`]).
    TooLarge,
    /// The job was cancelled while its input was read.
    Cancelled,
    /// Reading the input took longer than [`CopyLimits::deadline`] allows.
    TimedOut,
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
            Self::OutputChanged => "output target not approved",
            Self::TooLarge => "input too large",
            Self::Cancelled => "cancelled",
            Self::TimedOut => "reading the input timed out",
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

const CHUNK: usize = 256 * 1024;

/// Reads `reader` to the end, hashing it and, with `copy`, writing it there as well, within
/// `limits`: the bytes actually read are counted (whatever the file claims its size is), and the
/// cancel flag and the deadline are checked before every chunk.
fn hash_stream(
    mut reader: impl Read,
    mut copy: Option<&mut dyn Write>,
    limits: &CopyLimits<'_>,
) -> Result<(u64, [u8; 32]), ApprovalError> {
    let unreadable = |_| ApprovalError::InputUnreadable;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    let mut len = 0u64;
    loop {
        limits.check()?;
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(ApprovalError::InputUnreadable),
        };
        len += n as u64;
        if len > limits.max_bytes {
            return Err(ApprovalError::TooLarge);
        }
        hasher.update(&buffer[..n]);
        if let Some(out) = copy.as_mut() {
            out.write_all(&buffer[..n]).map_err(unreadable)?;
        }
    }
    if let Some(out) = copy.as_mut() {
        out.flush().map_err(unreadable)?;
    }
    Ok((len, hasher.finalize().into()))
}

/// Opens `path` for reading; a file that says it is larger than the limit is refused unread.
fn open_input(path: &Path, limits: &CopyLimits<'_>) -> Result<std::fs::File, ApprovalError> {
    limits.check()?;
    let file = std::fs::File::open(path).map_err(|_| ApprovalError::InputUnreadable)?;
    let meta = file
        .metadata()
        .map_err(|_| ApprovalError::InputUnreadable)?;
    if meta.is_file() && meta.len() > limits.max_bytes {
        return Err(ApprovalError::TooLarge);
    }
    Ok(file)
}

fn digest_file(path: &Path, limits: &CopyLimits<'_>) -> Result<(u64, [u8; 32]), ApprovalError> {
    hash_stream(open_input(path, limits)?, None, limits)
}

impl InputSnapshot {
    /// Hashes the files the run will read, within `limits`.
    pub fn capture(paths: &[PathBuf], limits: &CopyLimits<'_>) -> Result<Self, ApprovalError> {
        let files = paths
            .iter()
            .map(|path| {
                let (len, sha256) = digest_file(path, limits)?;
                Ok(FileDigest {
                    path: path.clone(),
                    len,
                    sha256,
                })
            })
            .collect::<Result<_, ApprovalError>>()?;
        Ok(Self { files })
    }

    /// Reads every file again (within `limits`) and compares it with the snapshot.
    pub fn verify(&self, limits: &CopyLimits<'_>) -> Result<(), ApprovalError> {
        for file in &self.files {
            let (len, sha256) = digest_file(&file.path, limits)?;
            if len != file.len || sha256 != file.sha256 {
                return Err(ApprovalError::InputChanged);
            }
        }
        Ok(())
    }

    /// Copies every file of `paths` once into `dest_dir` (as `input-<n>` plus the original
    /// extension), hashing the bytes while they are copied. Returns the snapshot of what was
    /// copied (it names the originals, so it compares with a [`Self::capture`] of them) and the
    /// copies. A job reads only these copies, so a change of an original during the job cannot
    /// reach it, and all requests of the job see the same bytes.
    ///
    /// Only files this call created are ever deleted: a name that is already taken in `dest_dir`
    /// refuses the copy ([`ApprovalError::InputUnreadable`]) and that file stays as it is. On any
    /// failure the copies made so far by this call are removed again, also when a file is too
    /// large, the job is cancelled or the time is up meanwhile (`limits`). Copies are made 0600.
    pub fn copy_into(
        paths: &[PathBuf],
        dest_dir: &Path,
        limits: &CopyLimits<'_>,
    ) -> Result<(Self, Vec<PathBuf>), ApprovalError> {
        let mut files = Vec::with_capacity(paths.len());
        let mut copies: Vec<PathBuf> = Vec::with_capacity(paths.len());
        for (n, path) in paths.iter().enumerate() {
            match copy_one(path, &dest_dir.join(copy_name(path, n)), limits) {
                Ok((target, len, sha256)) => {
                    copies.push(target);
                    files.push(FileDigest {
                        path: path.clone(),
                        len,
                        sha256,
                    });
                }
                Err(e) => {
                    remove_all(&copies);
                    return Err(e);
                }
            }
        }
        Ok((Self { files }, copies))
    }

    /// Whether `other` holds the same content (length and SHA-256, file by file).
    pub fn same_content(&self, other: &InputSnapshot) -> bool {
        self.files.len() == other.files.len()
            && self
                .files
                .iter()
                .zip(&other.files)
                .all(|(a, b)| a.len == b.len && a.sha256 == b.sha256)
    }

    /// [`Self::copy_into`] for the files of this snapshot, checked against it: the run then reads
    /// copies whose bytes are exactly the approved ones, so a change of the original after this
    /// check cannot reach the run. Copies whose bytes differ are deleted again (only the copies
    /// this call made) and the run is refused.
    pub fn materialize(
        &self,
        dest_dir: &Path,
        limits: &CopyLimits<'_>,
    ) -> Result<Vec<PathBuf>, ApprovalError> {
        let paths: Vec<PathBuf> = self.files.iter().map(|f| f.path.clone()).collect();
        let (copied, copies) = Self::copy_into(&paths, dest_dir, limits)?;
        if !copied.same_content(self) {
            remove_all(&copies);
            return Err(ApprovalError::InputChanged);
        }
        Ok(copies)
    }
}

fn copy_name(source: &Path, n: usize) -> String {
    match source.extension().and_then(|e| e.to_str()) {
        Some(ext) if ext.chars().all(|c| c.is_ascii_alphanumeric()) => format!("input-{n}.{ext}"),
        _ => format!("input-{n}"),
    }
}

fn remove_all(created: &[PathBuf]) {
    for path in created {
        let _ = std::fs::remove_file(path);
    }
}

/// Copies `source` to the new file `target` (mode 0600, never through a link) and hashes it,
/// within `limits`. `target` is removed again on a failure only once this call has created it; a
/// file that was there before is never touched.
fn copy_one(
    source: &Path,
    target: &Path,
    limits: &CopyLimits<'_>,
) -> Result<(PathBuf, u64, [u8; 32]), ApprovalError> {
    let input = open_input(source, limits)?;
    let mut out = crate::workspace::create_private_file(target)
        .map_err(|_| ApprovalError::InputUnreadable)?;
    // From here on the file is ours.
    match hash_stream(input, Some(&mut out), limits) {
        Ok((len, sha256)) => Ok((target.to_path_buf(), len, sha256)),
        Err(e) => {
            drop(out);
            let _ = std::fs::remove_file(target);
            Err(e)
        }
    }
}

/// Where a run writes, as the approval binds it.
#[derive(Clone, PartialEq, Eq)]
pub enum OutputTarget {
    /// Fresh, empty folders the app makes for this run below `root` (its own cache). Nothing of
    /// the user is written; keeping the result somewhere is a save of its own, with its own target.
    AppTemporary { root: PathBuf },
    /// A folder the user chose as the final destination. Another folder needs a new approval.
    UserChosen { folder: PathBuf },
}

impl std::fmt::Debug for OutputTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // No path: the target is told apart by its kind only.
        f.write_str(match self {
            Self::AppTemporary { .. } => "AppTemporary",
            Self::UserChosen { .. } => "UserChosen",
        })
    }
}

/// `path` as the file system resolves it (links followed), when it exists.
fn resolved(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok()
}

impl OutputTarget {
    /// The same target with its folder resolved (links followed), so two spellings of one
    /// folder bind alike and a link swapped later does not pass for the approved folder.
    fn resolved(&self) -> Self {
        let resolve = |p: &PathBuf| resolved(p).unwrap_or_else(|| p.clone());
        match self {
            Self::AppTemporary { root } => Self::AppTemporary {
                root: resolve(root),
            },
            Self::UserChosen { folder } => Self::UserChosen {
                folder: resolve(folder),
            },
        }
    }

    fn path(&self) -> &Path {
        match self {
            Self::AppTemporary { root } => root,
            Self::UserChosen { folder } => folder,
        }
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
    /// Where the run writes (bound into the approval).
    pub output: OutputTarget,
    /// The folders the run's steps actually write into; each must be allowed by the approved
    /// [`OutputTarget`] ([`ApprovalBinding::check_output_dir`]).
    pub output_dirs: Vec<PathBuf>,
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
    /// Resolved when approved.
    output: OutputTarget,
    generation: u64,
    approved_at_ms: u64,
    valid_for_ms: u64,
}

impl std::fmt::Debug for ApprovalBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApprovalBinding")
            .field("generation", &self.generation)
            .field("files", &self.input.files.len())
            .field("output", &self.output)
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
            output: request.output.resolved(),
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
    /// The approved output target (paths resolved).
    pub fn output(&self) -> &OutputTarget {
        &self.output
    }

    /// Whether the run may write into `dir`: for [`OutputTarget::AppTemporary`] an existing, empty
    /// folder strictly below the approved root (a fresh folder of this run); for
    /// [`OutputTarget::UserChosen`] exactly the approved folder. Links are followed first.
    pub fn check_output_dir(&self, dir: &Path) -> Result<(), ApprovalError> {
        let actual = resolved(dir)
            .filter(|p| p.is_dir())
            .ok_or(ApprovalError::OutputChanged)?;
        let allowed = match &self.output {
            OutputTarget::AppTemporary { root } => {
                actual != *root
                    && actual.starts_with(root)
                    && std::fs::read_dir(&actual).is_ok_and(|mut d| d.next().is_none())
            }
            OutputTarget::UserChosen { folder } => actual == *folder,
        };
        if allowed {
            Ok(())
        } else {
            Err(ApprovalError::OutputChanged)
        }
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
            "output": format!("{:?}", self.output),
        });
        hasher.update(canonical(&text).to_string().as_bytes());
        for file in &self.input.files {
            hasher.update(file.path.to_string_lossy().as_bytes());
            hasher.update([0]);
        }
        hasher.update(self.output.path().to_string_lossy().as_bytes());
        hasher.finalize().into()
    }

    /// Every check but the input content, cheapest first (the output folders come last).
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
        if request.output.resolved() != self.output {
            return Err(ApprovalError::OutputChanged);
        }
        request
            .output_dirs
            .iter()
            .try_for_each(|dir| self.check_output_dir(dir))
    }

    /// Refuses the run unless it does exactly what was approved, in the state it was approved
    /// in: not expired, same catalog generation, same model, objects, connector inputs and
    /// parameters, the printer resolving to the same spec, the same output target with every
    /// folder the run writes into allowed by it, and the input files unchanged (read and hashed
    /// again now).
    pub fn verify_before_run(
        &self,
        request: &RunRequest,
        context: &ApprovalContext<'_>,
        limits: &CopyLimits<'_>,
    ) -> Result<(), ApprovalError> {
        self.check_fields(request, context)?;
        self.input.verify(limits)
    }

    /// [`Self::verify_before_run`], but the input is checked while it is copied into `dest_dir`;
    /// the run reads the returned copies, so nothing can change between check and read.
    pub fn verify_and_materialize(
        &self,
        request: &RunRequest,
        context: &ApprovalContext<'_>,
        dest_dir: &Path,
        limits: &CopyLimits<'_>,
    ) -> Result<Vec<PathBuf>, ApprovalError> {
        self.check_fields(request, context)?;
        self.input.materialize(dest_dir, limits)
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
            output: OutputTarget::AppTemporary {
                root: std::env::temp_dir().join("splitter-session-no-such-root"),
            },
            output_dirs: Vec::new(),
        }
    }

    fn printer() -> Value {
        json!({"name": "P", "bed": {"shape": "rect", "width": 256, "depth": 256}, "height": 256,
            "margin": 2, "keepOuts": [{"x": 0, "y": 0, "w": 10, "d": 10}]})
    }

    fn bound(dir: &Dir) -> (ApprovalBinding, PathBuf) {
        let file = dir.0.join("model.3mf");
        std::fs::write(&file, b"model bytes").unwrap();
        let snapshot =
            InputSnapshot::capture(std::slice::from_ref(&file), &CopyLimits::default()).unwrap();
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
        assert_eq!(
            binding.verify_before_run(&same, &context(&p), &CopyLimits::default()),
            Ok(())
        );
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
            binding.verify_before_run(&r, &ctx, &CopyLimits::default())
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
            binding.verify_before_run(&request(), &context(&other_printer), &CopyLimits::default()),
            Err(ApprovalError::PrinterChanged),
            "a changed keep-out zone is another printer"
        );
        let no_printer = ApprovalContext {
            printer: None,
            ..ctx
        };
        assert_eq!(
            binding.verify_before_run(&request(), &no_printer, &CopyLimits::default()),
            Err(ApprovalError::PrinterChanged)
        );
        let later = ApprovalContext {
            generation: 5,
            ..ctx
        };
        assert_eq!(
            binding.verify_before_run(&request(), &later, &CopyLimits::default()),
            Err(ApprovalError::CatalogChanged)
        );
        let expired = ApprovalContext {
            now_ms: 61_000,
            ..ctx
        };
        assert_eq!(
            binding.verify_before_run(&request(), &expired, &CopyLimits::default()),
            Err(ApprovalError::Expired)
        );
        // Same length, other content: the hash finds it.
        std::fs::write(&file, b"model bytez").unwrap();
        assert_eq!(
            binding.verify_before_run(&request(), &ctx, &CopyLimits::default()),
            Err(ApprovalError::InputChanged)
        );
        std::fs::remove_file(&file).unwrap();
        assert_eq!(
            binding.verify_before_run(&request(), &ctx, &CopyLimits::default()),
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
            .verify_and_materialize(&request(), &context(&p), &out, &CopyLimits::default())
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
            binding.verify_and_materialize(&request(), &context(&p), &out2, &CopyLimits::default()),
            Err(ApprovalError::InputChanged)
        );
        assert_eq!(
            std::fs::read_dir(&out2).unwrap().count(),
            0,
            "no copy is left behind"
        );
    }

    #[test]
    fn materialize_never_deletes_a_file_that_was_there_before() {
        let dir = Dir::new("collision");
        let (binding, _) = bound(&dir);
        let p = printer();
        let out = dir.0.join("run");
        std::fs::create_dir_all(&out).unwrap();
        let taken = out.join("input-0.3mf");
        std::fs::write(&taken, b"earlier verified input").unwrap();
        assert_eq!(
            binding.verify_and_materialize(&request(), &context(&p), &out, &CopyLimits::default()),
            Err(ApprovalError::InputUnreadable),
            "the name is taken: no copy"
        );
        assert_eq!(
            std::fs::read(&taken).unwrap(),
            b"earlier verified input",
            "the file that was there stays as it was"
        );
    }

    #[test]
    fn materializing_twice_into_one_folder_keeps_the_first_copy() {
        let dir = Dir::new("twice");
        let (binding, _) = bound(&dir);
        let p = printer();
        let out = dir.0.join("run");
        std::fs::create_dir_all(&out).unwrap();
        let first = binding
            .verify_and_materialize(&request(), &context(&p), &out, &CopyLimits::default())
            .unwrap();
        for _ in 0..3 {
            assert_eq!(
                binding.verify_and_materialize(
                    &request(),
                    &context(&p),
                    &out,
                    &CopyLimits::default()
                ),
                Err(ApprovalError::InputUnreadable)
            );
            assert_eq!(std::fs::read(&first[0]).unwrap(), b"model bytes");
        }
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_copy_removes_only_what_this_call_made() {
        let dir = Dir::new("partial");
        let a = dir.0.join("a.stl");
        std::fs::write(&a, b"a").unwrap();
        let missing = dir.0.join("gone.stl");
        let out = dir.0.join("run");
        std::fs::create_dir_all(&out).unwrap();
        let other = out.join("keep.txt");
        std::fs::write(&other, b"x").unwrap();
        assert_eq!(
            InputSnapshot::copy_into(&[a.clone(), missing], &out, &CopyLimits::default()).err(),
            Some(ApprovalError::InputUnreadable)
        );
        assert!(!out.join("input-0.stl").exists(), "its own copy is gone");
        assert!(other.exists(), "everything else stays");
        // A second file of the same name is refused, the first one is kept.
        let (snapshot, copies) =
            InputSnapshot::copy_into(std::slice::from_ref(&a), &out, &CopyLimits::default())
                .unwrap();
        assert_eq!(
            InputSnapshot::copy_into(std::slice::from_ref(&a), &out, &CopyLimits::default()).err(),
            Some(ApprovalError::InputUnreadable)
        );
        assert_eq!(std::fs::read(&copies[0]).unwrap(), b"a");
        assert!(
            snapshot.same_content(&InputSnapshot::capture(&[a], &CopyLimits::default()).unwrap())
        );
    }

    #[test]
    fn the_output_target_is_bound_and_checked_where_the_run_writes() {
        let dir = Dir::new("output");
        let file = dir.0.join("model.3mf");
        std::fs::write(&file, b"model bytes").unwrap();
        let root = dir.0.join("cache");
        let fresh = root.join("job-1");
        std::fs::create_dir_all(&fresh).unwrap();
        let p = printer();
        let mut approved = request();
        approved.output = OutputTarget::AppTemporary { root: root.clone() };
        let binding = ApprovalBinding::new(
            &approved,
            InputSnapshot::capture(std::slice::from_ref(&file), &CopyLimits::default()).unwrap(),
            Some(&p),
            4,
            1_000,
            60_000,
        );
        let ctx = context(&p);
        let with_dirs = |dirs: Vec<PathBuf>| {
            let mut r = approved.clone();
            r.output_dirs = dirs;
            binding.verify_before_run(&r, &ctx, &CopyLimits::default())
        };
        assert_eq!(with_dirs(vec![fresh.clone()]), Ok(()));
        // Another spelling of the same folder is the same folder.
        assert_eq!(with_dirs(vec![root.join(".").join("job-1")]), Ok(()));
        assert_eq!(
            with_dirs(vec![root.clone()]),
            Err(ApprovalError::OutputChanged),
            "the root itself is no fresh folder of the run"
        );
        assert_eq!(
            with_dirs(vec![dir.0.clone()]),
            Err(ApprovalError::OutputChanged),
            "outside the app's root"
        );
        assert_eq!(
            with_dirs(vec![root.join("missing")]),
            Err(ApprovalError::OutputChanged)
        );
        std::fs::write(fresh.join("left.3mf"), b"x").unwrap();
        assert_eq!(
            with_dirs(vec![fresh.clone()]),
            Err(ApprovalError::OutputChanged),
            "a folder with files in it is not fresh"
        );
        // Another destination, or the user's folder instead of the app's: approve again.
        let mut elsewhere = approved.clone();
        elsewhere.output = OutputTarget::AppTemporary {
            root: dir.0.clone(),
        };
        assert_eq!(
            binding.verify_before_run(&elsewhere, &ctx, &CopyLimits::default()),
            Err(ApprovalError::OutputChanged)
        );
        let mut user = approved.clone();
        user.output = OutputTarget::UserChosen {
            folder: root.clone(),
        };
        assert_eq!(
            binding.verify_before_run(&user, &ctx, &CopyLimits::default()),
            Err(ApprovalError::OutputChanged)
        );
        assert_ne!(
            binding.digest(),
            ApprovalBinding::new(
                &user,
                InputSnapshot::capture(std::slice::from_ref(&file), &CopyLimits::default())
                    .unwrap(),
                Some(&p),
                4,
                1_000,
                60_000
            )
            .digest()
        );
    }

    #[test]
    fn a_user_chosen_folder_binds_exactly_that_folder() {
        let dir = Dir::new("user-folder");
        let file = dir.0.join("model.3mf");
        std::fs::write(&file, b"model bytes").unwrap();
        let (a, b) = (dir.0.join("a"), dir.0.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        // The user's folder may hold files; only the folder itself counts.
        std::fs::write(a.join("other.stl"), b"x").unwrap();
        let p = printer();
        let mut approved = request();
        approved.output = OutputTarget::UserChosen { folder: a.clone() };
        approved.output_dirs = vec![a.clone()];
        let binding = ApprovalBinding::new(
            &approved,
            InputSnapshot::capture(std::slice::from_ref(&file), &CopyLimits::default()).unwrap(),
            Some(&p),
            4,
            1_000,
            60_000,
        );
        assert_eq!(
            binding.verify_before_run(&approved, &context(&p), &CopyLimits::default()),
            Ok(())
        );
        let mut moved = approved.clone();
        moved.output_dirs = vec![b.clone()];
        assert_eq!(
            binding.verify_before_run(&moved, &context(&p), &CopyLimits::default()),
            Err(ApprovalError::OutputChanged),
            "the same approval cannot write into folder B"
        );
        assert_eq!(
            binding.check_output_dir(&b),
            Err(ApprovalError::OutputChanged)
        );
        assert!(!format!("{binding:?}").contains(&*a.to_string_lossy()));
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
    fn a_file_over_the_limit_is_refused_unread_and_leaves_no_copy() {
        let dir = Dir::new("limit");
        let small = dir.0.join("small.stl");
        std::fs::write(&small, b"0123456789").unwrap();
        // Sparse: claims a size over the limit without using the disk.
        let sparse = dir.0.join("sparse.3mf");
        std::fs::File::create(&sparse)
            .unwrap()
            .set_len(1024 * 1024 + 1)
            .unwrap();
        let out = dir.0.join("run");
        std::fs::create_dir_all(&out).unwrap();
        let limits = CopyLimits {
            max_bytes: 1024 * 1024,
            ..CopyLimits::default()
        };
        assert_eq!(
            InputSnapshot::copy_into(&[small.clone(), sparse.clone()], &out, &limits).err(),
            Some(ApprovalError::TooLarge)
        );
        assert_eq!(
            std::fs::read_dir(&out).unwrap().count(),
            0,
            "own copies removed"
        );
        assert_eq!(
            InputSnapshot::capture(std::slice::from_ref(&sparse), &limits).err(),
            Some(ApprovalError::TooLarge)
        );
        let tight = CopyLimits {
            max_bytes: 9,
            ..CopyLimits::default()
        };
        assert_eq!(
            InputSnapshot::capture(std::slice::from_ref(&small), &tight).err(),
            Some(ApprovalError::TooLarge)
        );
        let exact = CopyLimits {
            max_bytes: 10,
            ..CopyLimits::default()
        };
        assert!(InputSnapshot::capture(std::slice::from_ref(&small), &exact).is_ok());
        assert_eq!(
            CopyLimits::default().max_bytes,
            splitter_protocol::DEFAULT_MAX_FILE_BYTES,
            "the engine's own input limit, shared, not copied"
        );
    }

    /// A reader that claims nothing about its size and never ends, like a file that keeps growing.
    struct Endless(u64);
    impl Read for Endless {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.0 += buf.len() as u64;
            buf.fill(7);
            Ok(buf.len())
        }
    }

    #[test]
    fn the_bytes_actually_read_count_not_the_size_a_file_claims() {
        let limits = CopyLimits {
            max_bytes: 3 * CHUNK as u64 + 5,
            ..CopyLimits::default()
        };
        let mut sink = Vec::new();
        let mut endless = Endless(0);
        assert_eq!(
            hash_stream(&mut endless, Some(&mut sink), &limits).err(),
            Some(ApprovalError::TooLarge)
        );
        assert!(
            endless.0 <= limits.max_bytes + CHUNK as u64,
            "stops within a chunk"
        );
        assert!(sink.len() as u64 <= limits.max_bytes);
    }

    #[cfg(unix)]
    #[test]
    fn a_growing_file_is_cut_off_at_the_limit_and_its_partial_copy_removed() {
        // /dev/zero says it is empty and never ends.
        let dir = Dir::new("growing");
        let limits = CopyLimits {
            max_bytes: 2 * 1024 * 1024,
            ..CopyLimits::default()
        };
        assert_eq!(
            InputSnapshot::copy_into(&[PathBuf::from("/dev/zero")], &dir.0, &limits).err(),
            Some(ApprovalError::TooLarge)
        );
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0);
    }

    #[test]
    fn a_cancelled_or_late_copy_stops_and_removes_its_own_copy() {
        let dir = Dir::new("cancel");
        let file = dir.0.join("m.stl");
        std::fs::write(&file, vec![1u8; 3 * CHUNK]).unwrap();
        let cancel = AtomicBool::new(true);
        assert_eq!(
            InputSnapshot::copy_into(
                std::slice::from_ref(&file),
                &dir.0,
                &CopyLimits::for_job(&cancel)
            )
            .err(),
            Some(ApprovalError::Cancelled)
        );
        let late = CopyLimits {
            deadline: Some(Instant::now()),
            ..CopyLimits::default()
        };
        assert_eq!(
            InputSnapshot::capture(std::slice::from_ref(&file), &late).err(),
            Some(ApprovalError::TimedOut)
        );
        // Cancelled between two chunks of the copy: the reader flips the flag.
        struct Flip<'a>(&'a AtomicBool, std::fs::File);
        impl Read for Flip<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                self.0.store(true, Ordering::SeqCst);
                self.1.read(buf)
            }
        }
        let flag = AtomicBool::new(false);
        let mut sink = Vec::new();
        let reader = Flip(&flag, std::fs::File::open(&file).unwrap());
        assert_eq!(
            hash_stream(reader, Some(&mut sink), &CopyLimits::for_job(&flag)).err(),
            Some(ApprovalError::Cancelled)
        );
        assert_eq!(sink.len(), CHUNK, "one chunk, then the cancel was seen");
        let names: Vec<_> = std::fs::read_dir(&dir.0)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            names,
            vec![std::ffi::OsString::from("m.stl")],
            "no copy left"
        );
    }

    #[cfg(unix)]
    #[test]
    fn copies_are_private_whatever_the_source_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Dir::new("private");
        let file = dir.0.join("m.3mf");
        std::fs::write(&file, b"secret model").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let out = dir.0.join("run");
        std::fs::create_dir_all(&out).unwrap();
        let (_, copies) =
            InputSnapshot::copy_into(std::slice::from_ref(&file), &out, &CopyLimits::default())
                .unwrap();
        let mode = std::fs::metadata(&copies[0]).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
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

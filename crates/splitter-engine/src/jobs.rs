//! Long-running requests. Each one checks its cancel flag between steps and
//! reports progress; none of them ever puts a path into an error object.

use crate::geometry::{Backend, CutOptions, GeometryError};
use crate::{mesh_io, ProgressSink};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use splitter_protocol::{
    ChecksumResult, CutPartInfo, CutPlane, CutPlaneArgs, CutPlaneResult, EngineError, ErrorKind, MAX_PARTS, MAX_PLANES,
};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn io_error(e: &io::Error) -> EngineError {
    match e.kind() {
        io::ErrorKind::NotFound => EngineError::new(ErrorKind::FileNotFound),
        io::ErrorKind::PermissionDenied => EngineError::new(ErrorKind::PermissionDenied),
        // The kind only: the OS message may quote the path.
        kind => EngineError::new(ErrorKind::Io).detail(format!("{kind:?}")),
    }
}

/// Opens an input file named by the catalog: absolute, a regular file, within the size limit.
pub(crate) fn open_input(path: &str, max_bytes: u64) -> Result<(File, u64), EngineError> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(EngineError::new(ErrorKind::PathNotAbsolute));
    }
    let metadata = std::fs::metadata(path).map_err(|e| io_error(&e))?;
    if !metadata.is_file() {
        return Err(EngineError::new(ErrorKind::NotAFile));
    }
    if metadata.len() > max_bytes {
        return Err(EngineError::new(ErrorKind::FileTooLarge).param("size", metadata.len()).param("max", max_bytes));
    }
    let file = File::open(path).map_err(|e| io_error(&e))?;
    Ok((file, metadata.len()))
}

pub(crate) fn checksum(path: &str, max_bytes: u64, cancel: &AtomicBool, progress: &mut ProgressSink<'_>) -> Result<Value, EngineError> {
    let (mut file, size) = open_input(path, max_bytes)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    progress.report(0, Some(size));
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(EngineError::new(ErrorKind::Cancelled));
        }
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(io_error(&e)),
        };
        done += read as u64;
        // A file that grows while it is read must not slip past the limit.
        if done > max_bytes {
            return Err(EngineError::new(ErrorKind::FileTooLarge).param("size", done).param("max", max_bytes));
        }
        hasher.update(&buffer[..read]);
        progress.report(done, Some(size.max(done)));
    }
    let sha256 = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(json!(ChecksumResult { size: done, sha256 }))
}

/// Diagnostic job: waits `ms` milliseconds in small steps.
pub(crate) fn wait(ms: u64, cancel: &AtomicBool, progress: &mut ProgressSink<'_>) -> Result<Value, EngineError> {
    let step = 10u64;
    let mut waited = 0u64;
    while waited < ms {
        if cancel.load(Ordering::Relaxed) {
            return Err(EngineError::new(ErrorKind::Cancelled));
        }
        std::thread::sleep(Duration::from_millis(step.min(ms - waited)));
        waited = (waited + step).min(ms);
        progress.report(waited, Some(ms));
    }
    Ok(json!({ "waited": ms }))
}

/// Adapter between a geometry backend and the protocol job.
struct ProtocolJob<'a, 'b> {
    cancel: &'a AtomicBool,
    progress: &'a mut ProgressSink<'b>,
}

impl crate::geometry::Job for ProtocolJob<'_, '_> {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn progress(&mut self, done: u64, total: Option<u64>) {
        self.progress.report(done, total);
    }
}

/// The output folder must exist, be a folder and be empty: the engine only adds
/// files there, so it can never replace something the user owns.
fn check_output_dir(path: &str) -> Result<std::path::PathBuf, EngineError> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(EngineError::new(ErrorKind::PathNotAbsolute));
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => EngineError::new(ErrorKind::OutputUnusable).detail("missing"),
        _ => io_error(&e),
    })?;
    if !metadata.is_dir() {
        return Err(EngineError::new(ErrorKind::OutputUnusable).detail("not a folder"));
    }
    if std::fs::read_dir(path).map_err(|e| io_error(&e))?.next().is_some() {
        return Err(EngineError::new(ErrorKind::OutputUnusable).detail("not empty"));
    }
    Ok(path.to_path_buf())
}

pub(crate) fn cut_plane(
    args: CutPlaneArgs,
    backend: &dyn Backend,
    max_bytes: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    if args.planes.is_empty() || args.planes.len() > MAX_PLANES {
        return Err(EngineError::new(ErrorKind::TooManyPlanes).param("count", args.planes.len()).param("max", MAX_PLANES));
    }
    let planes: Vec<CutPlane> = args
        .planes
        .iter()
        .enumerate()
        .map(|(i, p)| p.normalized().ok_or_else(|| EngineError::new(ErrorKind::InvalidPlane).param("plane", i + 1)))
        .collect::<Result<_, _>>()?;
    let output_dir = check_output_dir(&args.output_dir)?;
    let (file, size) = open_input(&args.input, max_bytes)?;

    progress.set_stage("read");
    progress.report(0, None);
    let mesh = mesh_io::read_stl(file, size, &|| cancel.load(Ordering::Relaxed)).map_err(|e| match e {
        mesh_io::ReadError::Cancelled => EngineError::new(ErrorKind::Cancelled),
        mesh_io::ReadError::TooManyTriangles(n) => {
            EngineError::new(ErrorKind::MeshUnreadable).param("triangles", n).param("max", mesh_io::MAX_TRIANGLES)
        }
        mesh_io::ReadError::Empty => EngineError::new(ErrorKind::MeshUnreadable).detail("empty"),
        mesh_io::ReadError::Malformed(why) => EngineError::new(ErrorKind::MeshUnreadable).detail(why),
    })?;

    progress.set_stage("cut");
    let options = CutOptions { cap: args.cap, separate_pieces: args.separate_pieces };
    let outcome = backend
        .cut_plane(&mesh, &planes, options, &mut ProtocolJob { cancel, progress })
        .map_err(|e| match e {
            GeometryError::Unsupported => EngineError::new(ErrorKind::Unsupported),
            GeometryError::Cancelled => EngineError::new(ErrorKind::Cancelled),
            GeometryError::NothingToCut => EngineError::new(ErrorKind::NothingToCut),
            GeometryError::Failed(why) => EngineError::new(ErrorKind::GeometryFailed).detail(why),
        })?;
    let pieces: Vec<_> = outcome.pieces.into_iter().filter(|p| !p.mesh.triangles.is_empty()).collect();
    if pieces.len() < 2 {
        return Err(EngineError::new(ErrorKind::NothingToCut));
    }
    if pieces.len() > MAX_PARTS {
        return Err(EngineError::new(ErrorKind::TooManyParts).param("count", pieces.len()).param("max", MAX_PARTS));
    }

    progress.set_stage("write");
    let total = pieces.len() as u64;
    let width = pieces.len().to_string().len().max(2);
    let mut parts = Vec::with_capacity(pieces.len());
    for (index, piece) in pieces.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(EngineError::new(ErrorKind::Cancelled));
        }
        let name = format!("part-{:0width$}.stl", index + 1);
        let target = output_dir.join(&name);
        // create_new: never follow or replace something that appeared meanwhile.
        let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(|e| io_error(&e))?;
        mesh_io::write_binary_stl(io::BufWriter::new(file), &piece.mesh).map_err(|e| io_error(&e))?;
        let measures = mesh_io::measure(&piece.mesh);
        parts.push(CutPartInfo {
            file: name,
            triangles: piece.mesh.triangles.len() as u64,
            volume_mm3: measures.volume,
            bbox_min: measures.bbox_min,
            bbox_max: measures.bbox_max,
            sides: piece.sides.clone(),
            watertight: measures.watertight,
        });
        progress.report(index as u64 + 1, Some(total));
    }
    let info = backend.info();
    Ok(json!(CutPlaneResult {
        parts,
        backend: format!("{} {}", info.name, info.version),
        exact: outcome.exact,
        capped: outcome.capped,
    }))
}

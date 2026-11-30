//! Generic engine operations of the "Split model" window: colour split, fit to
//! printer, repair, connectors and the read-only analyses. The window names the
//! operation and passes its arguments as JSON; this module fills in the paths
//! (never sent by the interface), runs the engine and keeps the output files in a
//! session, so saving and exporting work like they do after a plane cut.
use super::super::*;
use super::CUT_TIMEOUT;
use serde_json::{json, Map, Value};
use splitter_protocol::client::{ClientError, EngineClient, RequestOptions};
use splitter_protocol::cmd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Operations the window may start, with the way they take their output.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Output {
    /// Read-only: the answer is the result, no files.
    None,
    /// Writes parts into an empty folder (`outputDir`).
    Folder,
    /// Writes one file (`output`).
    File,
}

pub(crate) fn operation(op: &str) -> Option<(&'static str, Output)> {
    Some(match op {
        "analyze_colors" => (cmd::ANALYZE_COLORS, Output::None),
        "check_mesh" => (cmd::CHECK_MESH, Output::None),
        "plan_fit" => (cmd::PLAN_FIT, Output::None),
        "color_split" => (cmd::COLOR_SPLIT, Output::Folder),
        "fit_to_printer" => (cmd::FIT_TO_PRINTER, Output::Folder),
        "repair_mesh" => (cmd::REPAIR_MESH, Output::Folder),
        "simplify_mesh" => (cmd::SIMPLIFY_MESH, Output::Folder),
        "add_connectors" => (cmd::ADD_CONNECTORS, Output::Folder),
        "plan_connectors" => (cmd::PLAN_CONNECTORS, Output::None),
        "smooth_paint" => (cmd::SMOOTH_PAINT, Output::File),
        "paint_apply" => (cmd::PAINT_APPLY, Output::File),
        _ => return None,
    })
}

/// A plain file name (no folder part, not hidden).
fn plain_name(name: &str) -> bool {
    let path = Path::new(name);
    path.components().count() == 1
        && path.file_name().is_some_and(|n| n == name)
        && !name.starts_with('.')
}

/// Replaces every string `session:<id>/<file>` by the absolute path of that file in
/// the output folder of the session `<id>`. Anything else is an error: the interface
/// can only name files the engine wrote itself.
pub(crate) fn resolve_session_paths(value: &mut Value, sessions_root: &Path) -> CmdResult<()> {
    match value {
        Value::String(text) => {
            if let Some(rest) = text.strip_prefix("session:") {
                let (id, file) = rest
                    .split_once('/')
                    .ok_or_else(|| CmdError::coded(ErrorCode::ReqInvalidArguments))?;
                if !plain_name(id) || !plain_name(file) {
                    return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
                }
                let path = sessions_root.join(id).join("out").join(file);
                if !path.is_file() {
                    return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
                }
                *text = path.to_string_lossy().into_owned();
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .try_for_each(|v| resolve_session_paths(v, sessions_root))?,
        Value::Object(map) => map
            .values_mut()
            .try_for_each(|v| resolve_session_paths(v, sessions_root))?,
        _ => {}
    }
    Ok(())
}

/// The engine arguments: the interface's own plus `input` (the model, unless the
/// window named session files) and the output location.
pub(crate) fn engine_args(
    args: Value,
    output: Output,
    input: Option<&Path>,
    out_dir: &Path,
    out_file_name: &str,
) -> CmdResult<Value> {
    let Value::Object(mut map) = args else {
        if args.is_null() {
            return engine_args(
                Value::Object(Map::new()),
                output,
                input,
                out_dir,
                out_file_name,
            );
        }
        return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
    };
    // The interface never sends a path of its own: only `session:<id>/<file>`, which
    // `resolve_session_paths` has turned into a file below the sessions folder by now.
    let sessions = out_dir.parent().and_then(Path::parent);
    for key in ["input", "outputDir", "output"] {
        if map.get(key).is_some_and(|v| {
            v.as_str().is_some_and(|s| {
                !s.starts_with("session:")
                    && !(key == "input" && sessions.is_some_and(|root| Path::new(s).starts_with(root)))
            })
        }) {
            return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
        }
    }
    if !map.contains_key("input") {
        if let Some(input) = input {
            map.insert("input".into(), json!(input.to_string_lossy()));
        }
    }
    match output {
        Output::None => {}
        Output::Folder => {
            map.insert("outputDir".into(), json!(out_dir.to_string_lossy()));
        }
        Output::File => {
            map.insert(
                "output".into(),
                json!(out_dir.join(out_file_name).to_string_lossy()),
            );
        }
    }
    Ok(Value::Object(map))
}

/// The plain names of the regular files in `out`, sorted.
pub(crate) fn output_files(out: &Path) -> CmdResult<Vec<String>> {
    let mut files: Vec<String> = std::fs::read_dir(out)
        .map_err(|e| {
            CmdError::coded_with(ErrorCode::SplitterWriteFailed, [format!("{:?}", e.kind())])
        })?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| plain_name(n))
        .collect();
    files.sort();
    Ok(files)
}

/// Runs one engine request with progress and cancellation; returns the answer.
pub(crate) fn run_request(
    program: &Path,
    command: &str,
    args: Value,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(super::SplitProgress),
) -> CmdResult<Value> {
    let mut client = EngineClient::spawn(program, &super::client_options())
        .map_err(|e| super::split_error(None, e))?;
    let mut forward = |p: &splitter_protocol::Progress| {
        progress(super::SplitProgress {
            stage: p.stage.clone(),
            done: p.done,
            total: p.total,
        })
    };
    let options = RequestOptions {
        timeout: CUT_TIMEOUT,
        cancel: Some(cancel),
        on_progress: Some(&mut forward),
    };
    let answer = match client.request(command, args, options) {
        Ok(value) => value,
        Err(e) => return Err(super::split_error(Some(&client), e)),
    };
    let _ = client.shutdown(Duration::from_secs(3));
    if cancel.load(Ordering::Relaxed) {
        return Err(CmdError::expected("cancelled"));
    }
    if !answer.is_object() {
        return Err(super::split_error(
            None,
            ClientError::Protocol(command.into()),
        ));
    }
    Ok(answer)
}

/// The figures the window chose (`objectIds`), checked: a few distinct ids, or none for "all".
pub(crate) fn figure_ids(ids: Option<Vec<u32>>) -> CmdResult<Vec<u32>> {
    let mut ids = ids.unwrap_or_default();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() > MAX_FIGURES {
        return Err(CmdError::coded(ErrorCode::ReqInvalidArguments));
    }
    Ok(ids)
}

/// Most figures one request may name; files with more are worked on whole.
pub(crate) const MAX_FIGURES: usize = 4096;

/// The engine input limited to the figures `object_ids`: the engine writes a 3MF with only those
/// into `work_dir/figures`, and the operation reads that file. With no ids, or for a mesh file
/// (one figure), the input stays as it is.
pub(crate) fn input_for_figures(
    program: &Path,
    input: &Path,
    work_dir: &Path,
    object_ids: &[u32],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(super::SplitProgress),
) -> CmdResult<PathBuf> {
    let is_3mf = input
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("3mf"));
    if object_ids.is_empty() || !is_3mf {
        return Ok(input.to_path_buf());
    }
    let dir = work_dir.join("figures");
    std::fs::create_dir_all(&dir).map_err(|e| {
        CmdError::coded_with(ErrorCode::SplitterWriteFailed, [format!("{:?}", e.kind())])
    })?;
    let args = json!(splitter_protocol::SelectObjectsArgs {
        input: input.to_string_lossy().into_owned(),
        output_dir: dir.to_string_lossy().into_owned(),
        object_ids: object_ids.to_vec(),
    });
    let answer = run_request(program, cmd::SELECT_OBJECTS, args, cancel, progress)?;
    let done: splitter_protocol::SelectObjectsResult = serde_json::from_value(answer)
        .map_err(|_| super::split_error(None, ClientError::Protocol(cmd::SELECT_OBJECTS.into())))?;
    let file = dir.join(&done.file);
    if !plain_name(&done.file) || !file.is_file() {
        return Err(super::split_error(
            None,
            ClientError::Protocol(cmd::SELECT_OBJECTS.into()),
        ));
    }
    Ok(file)
}

/// The figures of the model file (3MF build objects) as the engine names them; one entry for a
/// mesh file. Read-only.
pub(crate) fn list_figures(
    program: &Path,
    input: &Path,
    cancel: &AtomicBool,
) -> CmdResult<Vec<splitter_protocol::ObjectInfo>> {
    let args = json!(splitter_protocol::ListObjectsArgs {
        input: input.to_string_lossy().into_owned(),
    });
    let answer = run_request(program, cmd::LIST_OBJECTS, args, cancel, &mut |_| {})?;
    let listed: splitter_protocol::ListObjectsResult = serde_json::from_value(answer)
        .map_err(|_| super::split_error(None, ClientError::Protocol(cmd::LIST_OBJECTS.into())))?;
    Ok(listed.objects)
}

/// The `printer` argument from a catalog printer: the engine plans with the same
/// bed shape, size and keep-out zones the printer manager shows.
pub(crate) fn printer_spec(conn: &Connection, printer_id: &str) -> CmdResult<Value> {
    let dto = super::super::printers::list_printers_with_conn(conn)?
        .into_iter()
        .find(|p| p.id == printer_id)
        .ok_or_else(|| CmdError::coded(ErrorCode::ReqInvalidArguments))?;
    let catalog: splitter_fit::CatalogPrinter =
        serde_json::from_value(serde_json::to_value(&dto).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let spec = splitter_fit::PrinterSpec::from_catalog(&catalog).map_err(|e| {
        log::info!(target: "splitter", "printer {printer_id} unusable for fitting: {e}");
        CmdError::coded(ErrorCode::ReqInvalidArguments)
    })?;
    serde_json::to_value(spec).map_err(|e| CmdError::from(e.to_string()))
}

//! The `splitter-plan` [`HandleResolver`] for an approved plan. It resolves the plan's handles
//! through the [`HandleRegistry`] (so an expired, revoked or stale handle stops the mapping) and
//! answers with the approved, frozen data: the verified input copies instead of the catalog file,
//! the printer spec of the approval instead of the current one, the output folders the executor
//! made for this run (each checked against the approved output target). The connector runs come
//! from sessions the executor pinned for the run.
//!
//! [`map_plan`](splitter_plan::map_plan) only learns "unresolved"; [`ApprovedResolver::error`]
//! keeps the typed reason for the caller.
use crate::approval::ApprovalBinding;
use crate::handles::{HandleError, HandleKind, HandleRegistry};
use splitter_plan::{ConnectorRun, Handle, HandleResolver};
use std::cell::Cell;
use std::path::PathBuf;

/// What a handle stands for in the catalog. No paths: those are looked up when needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandleTarget {
    /// Catalog id of a model.
    Model(i64),
    /// A session (run) by its id in the session store.
    Session(String),
    /// One output file of a session.
    Output { session: String, file: String },
    /// Catalog id of a printer.
    Printer(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolveError {
    Handle(HandleError),
    /// The handle is live but names something else than what was approved (another model, a
    /// session the executor did not pin for this run).
    NotApproved,
    /// The output folder of a step is not allowed by the approved output target.
    OutputNotApproved,
}

pub struct ApprovedResolver<'a> {
    binding: &'a ApprovalBinding,
    handles: &'a HandleRegistry<HandleTarget>,
    /// The input copies [`ApprovalBinding::verify_and_materialize`] returned.
    inputs: &'a [PathBuf],
    /// One empty folder per plan step.
    outputs: &'a [PathBuf],
    /// The parts and cut-face pairs of a session the executor pinned for this run.
    runs: &'a dyn Fn(&str) -> Option<ConnectorRun>,
    error: Cell<Option<ResolveError>>,
}

impl<'a> ApprovedResolver<'a> {
    pub fn new(
        binding: &'a ApprovalBinding,
        handles: &'a HandleRegistry<HandleTarget>,
        inputs: &'a [PathBuf],
        outputs: &'a [PathBuf],
        runs: &'a dyn Fn(&str) -> Option<ConnectorRun>,
    ) -> Self {
        Self {
            binding,
            handles,
            inputs,
            outputs,
            runs,
            error: Cell::new(None),
        }
    }

    /// Why the last handle did not resolve.
    pub fn error(&self) -> Option<ResolveError> {
        self.error.get()
    }

    fn fail<T>(&self, error: ResolveError) -> Option<T> {
        self.error.set(Some(error));
        None
    }

    fn target(&self, kind: HandleKind, handle: &Handle) -> Option<HandleTarget> {
        match self.handles.resolve(kind, handle.as_str()) {
            Ok(target) => Some(target),
            Err(e) => self.fail(ResolveError::Handle(e)),
        }
    }
}

impl HandleResolver for ApprovedResolver<'_> {
    fn model_path(&self, model: &Handle) -> Option<String> {
        match self.target(HandleKind::Model, model)? {
            HandleTarget::Model(id) if id == self.binding.model() => self
                .inputs
                .first()
                .map(|p| p.to_string_lossy().into_owned()),
            _ => self.fail(ResolveError::NotApproved),
        }
    }

    fn printer_spec(&self, printer: &Handle) -> Option<serde_json::Value> {
        match self.target(HandleKind::Printer, printer)? {
            HandleTarget::Printer(_) => match self.binding.printer() {
                Some(spec) => Some(spec.clone()),
                None => self.fail(ResolveError::NotApproved),
            },
            _ => self.fail(ResolveError::NotApproved),
        }
    }

    fn connector_run(&self, run: &Handle) -> Option<ConnectorRun> {
        match self.target(HandleKind::Run, run)? {
            HandleTarget::Session(id) => match (self.runs)(&id) {
                Some(run) => Some(run),
                None => self.fail(ResolveError::NotApproved),
            },
            _ => self.fail(ResolveError::NotApproved),
        }
    }

    /// The folder of `step`, only if the approval allows writing there (a fresh, empty folder
    /// below the approved app root, or exactly the folder the user approved).
    fn output_dir(&self, step: usize) -> Option<String> {
        let dir = self.outputs.get(step)?;
        match self.binding.check_output_dir(dir) {
            Ok(()) => Some(dir.to_string_lossy().into_owned()),
            Err(_) => self.fail(ResolveError::OutputNotApproved),
        }
    }
}

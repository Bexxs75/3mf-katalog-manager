//! The semantic check of a plan: ranges, step count, allowed handles and model-dependent rules.
//! It runs before a plan is shown as something that could be executed, in the interface and for
//! every plan an AI hands in alike. It never changes the plan: out-of-range values are refused,
//! not silently clamped, so what the user approves is what the AI wrote.
use crate::{limits as lim, *};
use std::collections::{BTreeMap, BTreeSet};

/// What the catalog knows about a model handle.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelLimits {
    /// World bounding box, mm (from `describe_model`).
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    /// Build objects of the model, for steps that name one.
    pub object_ids: BTreeSet<u32>,
    /// World bounding box (min, max) of every build object. Empty when the boxes are not known
    /// for all objects; a plane is then only compared with the box of the whole model. With
    /// them, a plane that runs through the gap between objects is refused before the user is
    /// asked, not by the run afterwards.
    pub object_boxes: Vec<([f64; 3], [f64; 3])>,
}

/// The handles a plan may use and what is known about them. Anything else is refused.
#[derive(Debug, Clone, Default)]
pub struct PlanContext {
    pub models: BTreeMap<Handle, ModelLimits>,
    pub printers: BTreeSet<Handle>,
    /// Earlier runs whose parts `connectors` steps may work on.
    pub runs: BTreeSet<Handle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlanIssueKind {
    SchemaVersion,
    StepCount,
    PlaneCount,
    UnknownHandle,
    MissingPrinter,
    /// A number is not finite or outside its range.
    OutOfRange,
    /// A plane does not cross the model's bounding box.
    PlaneOutsideModel,
    /// A plane crosses the model's bounding box but none of its objects (it lies in a gap).
    PlaneBetweenObjects,
    /// A plane's normal is zero or too short to give a direction.
    DegenerateNormal,
    UnknownObject,
    TextTooLong,
    TextHasControlCharacters,
    /// Each value is in its range, but together they are refused (for example a key play that is
    /// not smaller than the key depth, defaults counted in).
    ConflictingValues,
    /// A paint stroke lies outside the model's bounding box and cannot touch it.
    StrokeOutsideModel,
    /// A chain is longer than [`limits::MAX_CHAIN_STEPS`].
    ChainTooLong,
    /// A step of a chain comes `after` itself or after a step that follows it.
    ChainCycle,
    /// `after` names a step the plan does not have (or the plan is not a chain).
    UnknownAfter,
    /// Two steps of a chain have the same `id`.
    DuplicateId,
    /// A step of a chain has no `id`.
    MissingId,
    /// `after` is only allowed on a `connectors` step whose predecessor is a `cut` step; any
    /// other step is to be sent as its own proposal once the user has approved the one before.
    ChainStepUnsupported,
}

impl PlanIssueKind {
    /// A fixed sentence for the one refusal that tells the sender what to do instead; none of
    /// it comes from the plan.
    pub fn hint(self) -> &'static str {
        match self {
            Self::ChainStepUnsupported => {
                "In a chain only a connectors step may come after a cut step; send any other \
step as its own proposal after the user has approved the one before."
            }
            _ => "",
        }
    }
}

/// One refusal: which step (none for the plan itself), which field and why. It holds no value
/// from the plan, so showing it can never repeat an injected text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanIssue {
    pub step: Option<usize>,
    pub field: &'static str,
    pub kind: PlanIssueKind,
}

/// Most issues reported; a plan with more is just as refused.
const MAX_ISSUES: usize = 32;

/// A plan that passed [`validate`] against one [`PlanContext`]; the only input of [`map_plan`].
#[derive(Debug, Clone, PartialEq)]
pub struct ValidPlan(AiPlan);

impl ValidPlan {
    pub fn plan(&self) -> &AiPlan {
        &self.0
    }
}

struct Issues(Vec<PlanIssue>);
impl Issues {
    fn add(&mut self, step: Option<usize>, field: &'static str, kind: PlanIssueKind) {
        if self.0.len() < MAX_ISSUES {
            self.0.push(PlanIssue { step, field, kind });
        }
    }
    fn range(&mut self, step: Option<usize>, field: &'static str, v: f64, r: (f64, f64)) {
        if !(v.is_finite() && v >= r.0 && v <= r.1) {
            self.add(step, field, PlanIssueKind::OutOfRange);
        }
    }
    fn opt_range(
        &mut self,
        step: Option<usize>,
        field: &'static str,
        v: Option<f64>,
        r: (f64, f64),
    ) {
        if let Some(v) = v {
            self.range(step, field, v, r);
        }
    }
    fn int(&mut self, step: Option<usize>, field: &'static str, v: u32, r: (u32, u32)) {
        if v < r.0 || v > r.1 {
            self.add(step, field, PlanIssueKind::OutOfRange);
        }
    }
    fn text(&mut self, field: &'static str, text: &Option<UntrustedText>, max_chars: usize) {
        let Some(text) = text else { return };
        let text = text.as_untrusted_str();
        if text.chars().count() > max_chars {
            self.add(None, field, PlanIssueKind::TextTooLong);
        }
        if text.chars().any(|c| c.is_control() && c != '\n') {
            self.add(None, field, PlanIssueKind::TextHasControlCharacters);
        }
    }
    fn handle(&mut self, step: Option<usize>, field: &'static str, known: bool) {
        if !known {
            self.add(step, field, PlanIssueKind::UnknownHandle);
        }
    }
}

fn connector(i: &mut Issues, step: usize, c: &ConnectorChoice) {
    let s = Some(step);
    i.range(s, "sizeMm", c.size_mm, lim::CONNECTOR_SIZE_MM);
    i.range(s, "lengthMm", c.length_mm, lim::CONNECTOR_LENGTH_MM);
    i.range(
        s,
        "clearanceMm",
        c.clearance_mm,
        lim::CONNECTOR_CLEARANCE_MM,
    );
    match c.count {
        ConnectorCount::Fixed { count } => i.int(s, "count", count, lim::CONNECTOR_COUNT),
        ConnectorCount::Area { cm2 } => i.range(s, "cm2", cm2, lim::CONNECTOR_AREA_CM2),
        ConnectorCount::Coverage { percent } => {
            i.range(s, "percent", percent, lim::CONNECTOR_COVERAGE_PERCENT)
        }
    }
    i.opt_range(s, "minWallMm", c.min_wall_mm, lim::CONNECTOR_MIN_WALL_MM);
    i.opt_range(
        s,
        "minSpacingMm",
        c.min_spacing_mm,
        lim::CONNECTOR_MIN_SPACING_MM,
    );
}

/// `#RRGGBB`, nothing else (no names, no short form, no spaces).
fn is_hex_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// One paint stroke: its colour slot, its numbers, and (when the model is known) that it lies on
/// the model's bounding box. Nothing is clamped.
fn paint_stroke(
    i: &mut Issues,
    step: usize,
    stroke: &PaintStrokePlan,
    model: Option<&ModelLimits>,
) {
    let s = Some(step);
    let in_coords = |v: &[f64]| {
        v.iter()
            .all(|x| x.is_finite() && *x >= lim::COORD_MM.0 && *x <= lim::COORD_MM.1)
    };
    match *stroke {
        PaintStrokePlan::HeightRange {
            color,
            z_min_mm,
            z_max_mm,
        } => {
            i.int(s, "color", color, lim::FILAMENT);
            if !in_coords(&[z_min_mm, z_max_mm]) {
                i.add(s, "strokes", PlanIssueKind::OutOfRange);
            } else if z_min_mm >= z_max_mm {
                i.add(s, "strokes", PlanIssueKind::ConflictingValues);
            } else if model.is_some_and(|m| z_max_mm <= m.bbox_min[2] || z_min_mm >= m.bbox_max[2])
            {
                i.add(s, "strokes", PlanIssueKind::StrokeOutsideModel);
            }
        }
        PaintStrokePlan::Bucket {
            color,
            seed,
            normal,
        } => {
            i.int(s, "color", color, lim::FILAMENT);
            paint_seed(i, step, seed, normal, model);
        }
        PaintStrokePlan::Smart {
            color,
            seed,
            normal,
            max_edge_angle_deg,
        } => {
            i.int(s, "color", color, lim::FILAMENT);
            i.range(
                s,
                "maxEdgeAngleDeg",
                max_edge_angle_deg,
                lim::PAINT_EDGE_ANGLE_DEG,
            );
            paint_seed(i, step, seed, normal, model);
        }
    }
}

fn paint_seed(
    i: &mut Issues,
    step: usize,
    seed: [f64; 3],
    normal: [f64; 3],
    model: Option<&ModelLimits>,
) {
    let s = Some(step);
    if !seed
        .iter()
        .chain(&normal)
        .all(|v| v.is_finite() && *v >= lim::COORD_MM.0 && *v <= lim::COORD_MM.1)
    {
        i.add(s, "strokes", PlanIssueKind::OutOfRange);
    } else if normal.iter().map(|v| v * v).sum::<f64>().sqrt() < lim::MIN_NORMAL_LENGTH {
        i.add(s, "strokes", PlanIssueKind::DegenerateNormal);
    } else if model.is_some_and(|m| {
        (0..3).any(|k| {
            seed[k] < m.bbox_min[k] - lim::SEED_TOLERANCE_MM
                || seed[k] > m.bbox_max[k] + lim::SEED_TOLERANCE_MM
        })
    }) {
        i.add(s, "strokes", PlanIssueKind::StrokeOutsideModel);
    }
}

/// The plan's `paint` colours: slots in range, `#RRGGBB`, no slot twice.
fn paint_filaments(i: &mut Issues, step: usize, filaments: &[PaintFilamentPlan]) {
    let s = Some(step);
    if filaments.len() > lim::MAX_PAINT_FILAMENTS {
        i.add(s, "filaments", PlanIssueKind::OutOfRange);
    }
    let mut seen = BTreeSet::new();
    for f in filaments.iter().take(lim::MAX_PAINT_FILAMENTS) {
        i.int(s, "filaments", f.filament, lim::FILAMENT);
        if !is_hex_color(&f.color) {
            i.add(s, "filaments", PlanIssueKind::OutOfRange);
        }
        if !seen.insert(f.filament) {
            i.add(s, "filaments", PlanIssueKind::ConflictingValues);
        }
    }
}

/// The plane crosses the box: its corners lie on both sides by more than the minimum crossing.
fn crosses(origin: [f64; 3], normal: [f64; 3], min: [f64; 3], max: [f64; 3]) -> bool {
    let length = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
    if length < lim::MIN_NORMAL_LENGTH {
        return false;
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for corner in 0..8 {
        let d: f64 = (0..3)
            .map(|k| {
                let p = if corner >> k & 1 == 0 { min[k] } else { max[k] };
                (p - origin[k]) * normal[k]
            })
            .sum::<f64>()
            / length;
        lo = lo.min(d);
        hi = hi.max(d);
    }
    lo < -lim::MIN_CROSSING_MM && hi > lim::MIN_CROSSING_MM
}

/// The checks both entry points share. In a `chain` the steps are judged as a chain
/// ([`chain_structure`]), and a step that comes `after` another is only checked for types and
/// ranges: the model it will work on does not exist yet.
fn check_plan(plan: &AiPlan, context: &PlanContext, chain: bool) -> Issues {
    let mut i = Issues(Vec::new());
    if plan.schema_version != PLAN_SCHEMA_VERSION {
        i.add(None, "schemaVersion", PlanIssueKind::SchemaVersion);
    }
    if plan.steps.is_empty() {
        i.add(None, "steps", PlanIssueKind::StepCount);
    } else if chain && plan.steps.len() > lim::MAX_CHAIN_STEPS {
        i.add(None, "steps", PlanIssueKind::ChainTooLong);
    } else if !chain && plan.steps.len() > lim::MAX_STEPS {
        i.add(None, "steps", PlanIssueKind::StepCount);
    }
    i.text("title", &plan.title, lim::MAX_TITLE_CHARS);
    i.text("rationale", &plan.rationale, lim::MAX_RATIONALE_CHARS);
    let model = context.models.get(&plan.model);
    i.handle(None, "model", model.is_some());
    if let Some(printer) = &plan.printer {
        i.handle(None, "printer", context.printers.contains(printer));
    }
    if chain {
        chain_structure(&mut i, &plan.steps);
    }
    let mut planes_total = 0;
    for (n, step) in plan.steps.iter().enumerate() {
        let s = Some(n);
        if !chain && step.after().is_some() {
            // A plain plan has no chain, so there is nothing `after` could name.
            i.add(s, "after", PlanIssueKind::UnknownAfter);
        }
        // What a later step of a chain works on is not known yet: no check against the model.
        let model = if step.after().is_some() { None } else { model };
        match step {
            PlanStep::Cut { planes, .. } => {
                planes_total += planes.len();
                if planes.is_empty() || planes.len() > lim::MAX_PLANES_PER_CUT {
                    i.add(s, "planes", PlanIssueKind::PlaneCount);
                }
                for plane in planes.iter().take(lim::MAX_PLANES_PER_CUT) {
                    let (origin, normal, finite) = match *plane {
                        PlanePlacement::Axis { axis, offset_mm } => {
                            let k = axis as usize;
                            let (mut o, mut nrm) = ([0.0; 3], [0.0; 3]);
                            o[k] = offset_mm;
                            nrm[k] = 1.0;
                            (o, nrm, offset_mm.is_finite())
                        }
                        PlanePlacement::Free { origin, normal } => (
                            origin,
                            normal,
                            origin.iter().chain(&normal).all(|v| v.is_finite()),
                        ),
                    };
                    if !finite
                        || origin
                            .iter()
                            .chain(&normal)
                            .any(|v| *v < lim::COORD_MM.0 || *v > lim::COORD_MM.1)
                    {
                        i.add(s, "planes", PlanIssueKind::OutOfRange);
                    } else if normal.iter().map(|v| v * v).sum::<f64>().sqrt()
                        < lim::MIN_NORMAL_LENGTH
                    {
                        i.add(s, "planes", PlanIssueKind::DegenerateNormal);
                    } else if let Some(m) = model {
                        if !crosses(origin, normal, m.bbox_min, m.bbox_max) {
                            i.add(s, "planes", PlanIssueKind::PlaneOutsideModel);
                        } else if !m.object_boxes.is_empty()
                            && !m
                                .object_boxes
                                .iter()
                                .any(|(lo, hi)| crosses(origin, normal, *lo, *hi))
                        {
                            i.add(s, "planes", PlanIssueKind::PlaneBetweenObjects);
                        }
                    }
                }
            }
            PlanStep::Fit {
                min_wall_mm,
                min_part_mm,
                max_parts,
                part_gap_mm,
                connectors,
                ..
            } => {
                if plan.printer.is_none() {
                    i.add(s, "printer", PlanIssueKind::MissingPrinter);
                }
                i.opt_range(s, "minWallMm", *min_wall_mm, lim::MIN_WALL_MM);
                i.opt_range(s, "minPartMm", *min_part_mm, lim::MIN_PART_MM);
                if let Some(v) = max_parts {
                    i.int(s, "maxParts", *v, lim::MAX_PARTS);
                }
                i.opt_range(s, "partGapMm", *part_gap_mm, lim::PART_GAP_MM);
                if let Some(c) = connectors {
                    connector(&mut i, n, c);
                }
            }
            PlanStep::Connectors {
                run,
                connectors,
                after,
                ..
            } => {
                match (run, after) {
                    (Some(run), None) => i.handle(s, "run", context.runs.contains(run)),
                    // Works on the result of the step it comes after.
                    (None, Some(_)) => {}
                    (Some(_), Some(_)) => i.add(s, "run", PlanIssueKind::ConflictingValues),
                    (None, None) => i.handle(s, "run", false),
                }
                connector(&mut i, n, connectors);
            }
            PlanStep::Repair {
                object_id,
                min_part_volume_mm3,
                ..
            } => {
                if let (Some(id), Some(m)) = (object_id, model) {
                    if !m.object_ids.contains(id) {
                        i.add(s, "objectId", PlanIssueKind::UnknownObject);
                    }
                }
                i.opt_range(
                    s,
                    "minPartVolumeMm3",
                    *min_part_volume_mm3,
                    lim::REPAIR_MIN_PART_VOLUME_MM3,
                );
            }
            PlanStep::Paint {
                strokes, filaments, ..
            } => {
                if strokes.is_empty() || strokes.len() > lim::MAX_PAINT_STROKES {
                    i.add(s, "strokes", PlanIssueKind::OutOfRange);
                }
                for stroke in strokes.iter().take(lim::MAX_PAINT_STROKES) {
                    paint_stroke(&mut i, n, stroke, model);
                }
                paint_filaments(&mut i, n, filaments);
            }
            PlanStep::Simplify {
                object_id,
                keep_percent,
                max_error,
                ..
            } => {
                if let (Some(id), Some(m)) = (object_id, model) {
                    if !m.object_ids.contains(id) {
                        i.add(s, "objectId", PlanIssueKind::UnknownObject);
                    }
                }
                i.range(s, "keepPercent", *keep_percent, lim::KEEP_PERCENT);
                i.opt_range(s, "maxError", *max_error, lim::SIMPLIFY_MAX_ERROR_MM);
            }
            PlanStep::ColorSplit {
                selection,
                inlay_depth_mm,
                key_depth_mm,
                key_clearance_mm,
                layer_depth_mm,
                min_wall_mm,
                merge_below_mm2,
                ..
            } => {
                if let ColorSelection::Color { filament } = selection {
                    i.int(s, "filament", *filament, lim::FILAMENT);
                }
                i.opt_range(s, "inlayDepthMm", *inlay_depth_mm, lim::INLAY_DEPTH_MM);
                i.opt_range(s, "keyDepthMm", *key_depth_mm, lim::KEY_DEPTH_MM);
                i.opt_range(
                    s,
                    "keyClearanceMm",
                    *key_clearance_mm,
                    lim::KEY_CLEARANCE_MM,
                );
                i.opt_range(s, "layerDepthMm", *layer_depth_mm, lim::LAYER_DEPTH_MM);
                i.opt_range(s, "minWallMm", *min_wall_mm, lim::LAYER_MIN_WALL_MM);
                i.opt_range(s, "mergeBelowMm2", *merge_below_mm2, lim::MERGE_BELOW_MM2);
                // The engine checks the key of every colour split on its effective values, the
                // defaults included; the same rule here, so the plan is not refused at the run.
                let depth = key_depth_mm.unwrap_or(splitter_protocol::DEFAULT_KEY_DEPTH_MM);
                let play = key_clearance_mm.unwrap_or(splitter_protocol::DEFAULT_KEY_CLEARANCE_MM);
                if depth.is_finite()
                    && play.is_finite()
                    && splitter_protocol::check_key(depth, play)
                        == Err(splitter_protocol::KeyIssue::Clearance)
                    && (0.0..=1.0).contains(&play)
                {
                    i.add(s, "keyClearanceMm", PlanIssueKind::ConflictingValues);
                }
            }
        }
    }
    if planes_total > lim::MAX_PLANES_TOTAL {
        i.add(None, "steps", PlanIssueKind::PlaneCount);
    }
    i
}

/// Checks `plan` against what the catalog knows. Returns the plan as [`ValidPlan`], or every
/// issue found (at most 32).
pub fn validate(plan: AiPlan, context: &PlanContext) -> Result<ValidPlan, Vec<PlanIssue>> {
    let i = check_plan(&plan, context, false);
    if i.0.is_empty() {
        Ok(ValidPlan(plan))
    } else {
        Err(i.0)
    }
}

/// One step of a checked chain.
#[derive(Debug, Clone, PartialEq)]
pub struct ChainStep {
    pub id: StepId,
    /// The earlier step this one waits for; none for a step that works on the model as it is.
    pub after: Option<StepId>,
    pub step: PlanStep,
}

/// A chain that passed [`validate_chain`]: 1 to [`lim::MAX_CHAIN_STEPS`] named steps in order,
/// each `after` only an earlier one.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidChain {
    pub steps: Vec<ChainStep>,
}

/// The shape of a chain: every step named once, every `after` naming an earlier step.
fn chain_structure(i: &mut Issues, steps: &[PlanStep]) {
    let mut position: BTreeMap<&StepId, usize> = BTreeMap::new();
    for (n, step) in steps.iter().enumerate() {
        match step.id() {
            None => i.add(Some(n), "id", PlanIssueKind::MissingId),
            Some(id) => {
                if position.contains_key(id) {
                    i.add(Some(n), "id", PlanIssueKind::DuplicateId);
                } else {
                    position.insert(id, n);
                }
            }
        }
    }
    for (n, step) in steps.iter().enumerate() {
        let Some(after) = step.after() else { continue };
        match position.get(after) {
            None => i.add(Some(n), "after", PlanIssueKind::UnknownAfter),
            // Itself or a later step: the only way a loop can form, since an earlier step is the
            // only thing allowed.
            Some(&at) if at >= n => i.add(Some(n), "after", PlanIssueKind::ChainCycle),
            // Only connectors work on the result of a cut (through its run); every other kind
            // would run on the model as it was offered, not on what the step before made of it.
            Some(&at) => {
                let ok = matches!(step, PlanStep::Connectors { .. })
                    && matches!(steps[at], PlanStep::Cut { .. });
                if !ok {
                    i.add(Some(n), "after", PlanIssueKind::ChainStepUnsupported);
                }
            }
        }
    }
}

/// Checks a chain of steps. The structure is judged now (names, order, length); what a step
/// that comes `after` another works on does not exist yet, so its numbers are checked for types
/// and ranges only and the rest is left to the moment its predecessor is done.
pub fn validate_chain(plan: AiPlan, context: &PlanContext) -> Result<ValidChain, Vec<PlanIssue>> {
    let i = check_plan(&plan, context, true);
    if !i.0.is_empty() {
        return Err(i.0);
    }
    let steps = plan
        .steps
        .into_iter()
        .filter_map(|step| {
            // `chain_structure` found a name on every step.
            Some(ChainStep {
                id: step.id()?.clone(),
                after: step.after().cloned(),
                step,
            })
        })
        .collect();
    Ok(ValidChain { steps })
}

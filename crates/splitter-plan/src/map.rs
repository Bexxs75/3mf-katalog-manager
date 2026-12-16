//! Mapping a [`ValidPlan`] to the engine's own requests. This is a separate, tested step: the plan
//! never reaches the engine, only the typed argument structs of `splitter-protocol` do, built from
//! the plan's numbers and enums plus what the catalog resolves for the handles (paths, printer
//! spec, earlier runs, output folders). Titles and other plan texts are not used here.
use crate::{
    AiPlan, Axis, BedRotation, ColorMethod, ColorSelection, ConnectorChoice, ConnectorCount,
    ConnectorShape, CutDirections, Handle, HoleFill, Intersections, LayerConnection, Orientation,
    PaintStrokePlan, PegKind, PlanStep, PlanePlacement, ValidPlan,
};
use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};
use splitter_protocol as wire;
use splitter_protocol::{
    cmd, AddConnectorsArgs, ColorSplitArgs, ConnectorInput, ConnectorPair, CutPlane, CutPlaneArgs,
    FitToPrinterArgs, PaintApplyArgs, PaintFilament, PaintStroke, RepairMeshArgs, SimplifyMeshArgs,
};

/// The parts and cut-face pairs of an earlier run, as `add_connectors` takes them.
#[derive(Debug, Clone)]
pub struct ConnectorRun {
    pub parts: Vec<ConnectorInput>,
    pub pairs: Vec<ConnectorPair>,
}

/// What the catalog knows behind a handle. A `None` means the handle is not (or no longer) valid;
/// the mapping then fails and nothing is executed.
pub trait HandleResolver {
    /// The model file the engine reads.
    fn model_path(&self, model: &Handle) -> Option<String>;
    /// The fully resolved printer, as `PrinterSpec` JSON (bed shape, keep-outs, height, margin).
    fn printer_spec(&self, printer: &Handle) -> Option<Value>;
    fn connector_run(&self, run: &Handle) -> Option<ConnectorRun>;
    /// The empty folder step `step` writes into.
    fn output_dir(&self, step: usize) -> Option<String>;
}

/// An engine request, typed. [`EngineOp::cmd`] and [`EngineOp::args`] give what goes on the wire.
#[derive(Debug, Clone)]
pub enum EngineOp {
    CutPlane(CutPlaneArgs),
    FitToPrinter(FitToPrinterArgs),
    AddConnectors(AddConnectorsArgs),
    RepairMesh(RepairMeshArgs),
    ColorSplit(ColorSplitArgs),
    PaintApply(PaintApplyArgs),
    SimplifyMesh(SimplifyMeshArgs),
}

impl EngineOp {
    pub fn cmd(&self) -> &'static str {
        match self {
            Self::CutPlane(_) => cmd::CUT_PLANE,
            Self::FitToPrinter(_) => cmd::FIT_TO_PRINTER,
            Self::AddConnectors(_) => cmd::ADD_CONNECTORS,
            Self::RepairMesh(_) => cmd::REPAIR_MESH,
            Self::ColorSplit(_) => cmd::COLOR_SPLIT,
            Self::PaintApply(_) => cmd::PAINT_APPLY,
            Self::SimplifyMesh(_) => cmd::SIMPLIFY_MESH,
        }
    }
    pub fn args(&self) -> Value {
        match self {
            Self::CutPlane(a) => json!(a),
            Self::FitToPrinter(a) => json!(a),
            Self::AddConnectors(a) => json!(a),
            Self::RepairMesh(a) => json!(a),
            Self::ColorSplit(a) => json!(a),
            Self::PaintApply(a) => json!(a),
            Self::SimplifyMesh(a) => json!(a),
        }
    }
}

/// Name of the file a `paint` step writes into its output folder (the engine wants a file path,
/// the resolver gives a folder).
pub const PAINT_OUTPUT_FILE: &str = "painted.3mf";

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedOp {
    /// Index of the plan step.
    pub step: usize,
    pub op: EngineOp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapError {
    /// A handle the resolver no longer knows.
    UnresolvedHandle { step: Option<usize> },
    /// The engine's own argument type refused what was built (a bug in the mapping or an
    /// engine change); nothing is executed.
    EngineArguments { step: usize },
}

impl PartialEq for EngineOp {
    fn eq(&self, other: &Self) -> bool {
        self.cmd() == other.cmd() && self.args() == other.args()
    }
}

/// `T` built from JSON with the engine's own defaults for everything not named.
fn typed<T: DeserializeOwned>(value: Value, step: usize) -> Result<T, MapError> {
    serde_json::from_value(value).map_err(|_| MapError::EngineArguments { step })
}

fn connector_json(c: &ConnectorChoice) -> (Value, Value) {
    let shape = match c.shape {
        ConnectorShape::TriangularPrism => "triangular_prism",
        ConnectorShape::Cylinder => "cylinder",
        ConnectorShape::Cuboid => "cuboid",
    };
    let peg = match c.peg {
        PegKind::Partial => "partial",
        PegKind::Body => "body",
    };
    let count = match c.count {
        ConnectorCount::Fixed { count } => json!({"kind": "fixed", "count": count}),
        ConnectorCount::Area { cm2 } => json!({"kind": "area", "cm2": cm2}),
        ConnectorCount::Coverage { percent } => json!({"kind": "coverage", "percent": percent}),
    };
    (
        json!({
            "shape": shape, "peg": peg, "sizeMm": c.size_mm, "lengthMm": c.length_mm,
            "clearanceMm": c.clearance_mm
        }),
        count,
    )
}

fn plane(p: &PlanePlacement) -> CutPlane {
    match *p {
        PlanePlacement::Axis { axis, offset_mm } => {
            let (mut origin, mut normal) = ([0.0; 3], [0.0; 3]);
            let k = match axis {
                Axis::X => 0,
                Axis::Y => 1,
                Axis::Z => 2,
            };
            origin[k] = offset_mm;
            normal[k] = 1.0;
            CutPlane {
                origin,
                normal,
                region: None,
            }
        }
        PlanePlacement::Free { origin, normal } => CutPlane {
            origin,
            normal,
            region: None,
        },
    }
}

fn set(map: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        map.insert(key.into(), value);
    }
}

/// Maps a checked plan to engine requests, one per step, in order. The handles are resolved now,
/// so a handle that went stale between approval and execution fails here, before anything runs.
pub fn map_plan(
    plan: &ValidPlan,
    resolver: &dyn HandleResolver,
) -> Result<Vec<PlannedOp>, MapError> {
    let plan: &AiPlan = plan.plan();
    let input = resolver
        .model_path(&plan.model)
        .ok_or(MapError::UnresolvedHandle { step: None })?;
    let printer = plan
        .printer
        .as_ref()
        .map(|h| {
            resolver
                .printer_spec(h)
                .ok_or(MapError::UnresolvedHandle { step: None })
        })
        .transpose()?;
    let mut ops = Vec::with_capacity(plan.steps.len());
    for (n, step) in plan.steps.iter().enumerate() {
        let output_dir = resolver
            .output_dir(n)
            .ok_or(MapError::UnresolvedHandle { step: Some(n) })?;
        let op = match step {
            PlanStep::Cut {
                planes,
                cap,
                separate_pieces,
                ..
            } => EngineOp::CutPlane(CutPlaneArgs {
                // As the manual cut: 3MF parts even from an STL, connectors read the project form.
                output_format: Some(wire::OutputFormat::ThreeMf),
                input: input.clone(),
                output_dir,
                planes: planes.iter().map(plane).collect(),
                cap: *cap,
                separate_pieces: *separate_pieces,
            }),
            PlanStep::Fit {
                orientation,
                cut_directions,
                bed_rotation,
                min_wall_mm,
                min_part_mm,
                max_parts,
                part_gap_mm,
                connectors,
                ..
            } => {
                let mut options = Map::new();
                set(
                    &mut options,
                    "orientation",
                    orientation.map(|o| {
                        json!(match o {
                            Orientation::Fixed => "fixed",
                            Orientation::Free => "free",
                        })
                    }),
                );
                set(
                    &mut options,
                    "cutMode",
                    cut_directions.map(|d| {
                        json!(match d {
                            CutDirections::AxisAligned => "axisAligned",
                            CutDirections::Arbitrary => "arbitrary",
                        })
                    }),
                );
                set(
                    &mut options,
                    "bedRotation",
                    bed_rotation.map(|r| {
                        json!(match r {
                            BedRotation::AxisOnly => "axisOnly",
                            BedRotation::Free => "free",
                        })
                    }),
                );
                set(&mut options, "minWallMm", min_wall_mm.map(|v| json!(v)));
                set(&mut options, "minPartMm", min_part_mm.map(|v| json!(v)));
                set(&mut options, "maxParts", max_parts.map(|v| json!(v)));
                set(&mut options, "partGapMm", part_gap_mm.map(|v| json!(v)));
                let connectors = connectors
                    .as_ref()
                    .map(|c| {
                        let (spec, count) = connector_json(c);
                        let mut fields = Map::new();
                        fields.insert("spec".into(), spec);
                        fields.insert("count".into(), count);
                        set(&mut fields, "minWallMm", c.min_wall_mm.map(|v| json!(v)));
                        set(
                            &mut fields,
                            "minSpacingMm",
                            c.min_spacing_mm.map(|v| json!(v)),
                        );
                        typed::<wire::FitConnectors>(Value::Object(fields), n)
                    })
                    .transpose()?;
                EngineOp::FitToPrinter(FitToPrinterArgs {
                    input: input.clone(),
                    output_dir: Some(output_dir),
                    // `validate` demands a printer for fit steps, so this is always set.
                    printer: printer
                        .clone()
                        .ok_or(MapError::UnresolvedHandle { step: Some(n) })?,
                    options: Value::Object(options),
                    project_parts: connectors.is_some(),
                    connectors,
                })
            }
            PlanStep::Connectors {
                run, connectors, ..
            } => {
                // A step without a run waits for a chain predecessor; the catalog gives it a run
                // once that is done, so here it is not resolvable yet.
                let run = run
                    .as_ref()
                    .and_then(|run| resolver.connector_run(run))
                    .ok_or(MapError::UnresolvedHandle { step: Some(n) })?;
                let (spec, count) = connector_json(connectors);
                let mut args = Map::new();
                args.insert("parts".into(), json!(run.parts));
                args.insert("pairs".into(), json!(run.pairs));
                args.insert("outputDir".into(), json!(output_dir));
                args.insert("spec".into(), spec);
                args.insert("count".into(), count);
                set(
                    &mut args,
                    "minWallMm",
                    connectors.min_wall_mm.map(|v| json!(v)),
                );
                set(
                    &mut args,
                    "minSpacingMm",
                    connectors.min_spacing_mm.map(|v| json!(v)),
                );
                set(&mut args, "printer", printer.clone());
                EngineOp::AddConnectors(typed(Value::Object(args), n)?)
            }
            PlanStep::Repair {
                object_id,
                hole_fill,
                intersections,
                min_part_volume_mm3,
                ..
            } => EngineOp::RepairMesh(RepairMeshArgs {
                input: input.clone(),
                output_dir,
                object_id: *object_id,
                hole_fill: match hole_fill {
                    HoleFill::None => wire::HoleFill::None,
                    HoleFill::Small => wire::HoleFill::Small,
                    HoleFill::All => wire::HoleFill::All,
                },
                min_part_volume: *min_part_volume_mm3,
                intersections: match intersections {
                    Intersections::Keep => wire::Intersections::Keep,
                    Intersections::Union => wire::Intersections::Union,
                    Intersections::Voxel => wire::Intersections::Voxel,
                    Intersections::UnionThenVoxel => wire::Intersections::UnionThenVoxel,
                },
            }),
            PlanStep::ColorSplit {
                method,
                selection,
                inlay_depth_mm,
                key_depth_mm,
                key_clearance_mm,
                layer_depth_mm,
                min_wall_mm,
                merge_below_mm2,
                connection,
                ..
            } => {
                let mut args = Map::new();
                args.insert("input".into(), json!(input));
                args.insert("outputDir".into(), json!(output_dir));
                args.insert(
                    "method".into(),
                    json!(match method {
                        ColorMethod::Patch => "patch",
                        ColorMethod::Interlock => "interlock",
                        ColorMethod::Layer => "layer",
                    }),
                );
                args.insert(
                    "selection".into(),
                    match selection {
                        ColorSelection::All => json!({"kind": "all"}),
                        ColorSelection::Color { filament } => {
                            json!({"kind": "color", "filament": filament})
                        }
                    },
                );
                set(&mut args, "inlayDepthMm", inlay_depth_mm.map(|v| json!(v)));
                set(&mut args, "keyDepthMm", key_depth_mm.map(|v| json!(v)));
                set(
                    &mut args,
                    "keyClearanceMm",
                    key_clearance_mm.map(|v| json!(v)),
                );
                set(&mut args, "layerDepthMm", layer_depth_mm.map(|v| json!(v)));
                set(&mut args, "minWallMm", min_wall_mm.map(|v| json!(v)));
                set(
                    &mut args,
                    "mergeBelowMm2",
                    merge_below_mm2.map(|v| json!(v)),
                );
                set(
                    &mut args,
                    "connection",
                    connection.map(|c| {
                        json!(match c {
                            LayerConnection::Auto => "auto",
                            LayerConnection::Pegs => "pegs",
                            LayerConnection::Rebate => "rebate",
                            LayerConnection::Ribs => "ribs",
                            LayerConnection::None => "none",
                        })
                    }),
                );
                EngineOp::ColorSplit(typed(Value::Object(args), n)?)
            }
            PlanStep::Paint {
                strokes, filaments, ..
            } => EngineOp::PaintApply(PaintApplyArgs {
                input: input.clone(),
                output: std::path::Path::new(&output_dir)
                    .join(PAINT_OUTPUT_FILE)
                    .to_string_lossy()
                    .into_owned(),
                strokes: strokes
                    .iter()
                    .map(|s| match *s {
                        PaintStrokePlan::HeightRange {
                            color,
                            z_min_mm,
                            z_max_mm,
                        } => PaintStroke::HeightRange {
                            color,
                            z_min_mm,
                            z_max_mm,
                        },
                        PaintStrokePlan::Bucket {
                            color,
                            seed,
                            normal,
                        } => PaintStroke::Bucket {
                            color,
                            seed,
                            normal: Some(normal),
                        },
                        PaintStrokePlan::Smart {
                            color,
                            seed,
                            normal,
                            max_edge_angle_deg,
                        } => PaintStroke::Smart {
                            color,
                            seed,
                            normal: Some(normal),
                            max_edge_angle_deg,
                        },
                    })
                    .collect(),
                filaments: filaments
                    .iter()
                    .map(|f| PaintFilament {
                        filament: f.filament,
                        color: f.color.clone(),
                    })
                    .collect(),
            }),
            PlanStep::Simplify {
                object_id,
                keep_percent,
                max_error,
                ..
            } => EngineOp::SimplifyMesh(SimplifyMeshArgs {
                input: input.clone(),
                output_dir,
                object_id: *object_id,
                keep_percent: *keep_percent,
                max_error: *max_error,
            }),
        };
        ops.push(PlannedOp { step: n, op });
    }
    Ok(ops)
}

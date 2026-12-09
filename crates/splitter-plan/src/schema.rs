//! The JSON Schema (draft 2020-12) of [`crate::AiPlan`], written by hand from the same limits the
//! semantic check uses ([`crate::limits`]). A test walks every field of every plan variant and keeps
//! this schema and the types in step, and a small validator in the tests checks sample plans
//! against it. Rules that need the model (a plane must cross it, handles must be allowed) cannot
//! be expressed in a schema; [`crate::validate`] makes them.
use crate::limits as lim;
use serde_json::{json, Map, Value};

fn num(range: (f64, f64)) -> Value {
    json!({"type": "number", "minimum": range.0, "maximum": range.1})
}
fn int(range: (u32, u32)) -> Value {
    json!({"type": "integer", "minimum": range.0, "maximum": range.1})
}
fn choice(values: &[&str]) -> Value {
    json!({"type": "string", "enum": values})
}
fn object(required: &[&str], properties: Value) -> Value {
    json!({
        "type": "object",
        "required": required,
        "properties": properties,
        "additionalProperties": false
    })
}
/// An object variant selected by a constant tag field.
fn tagged(tag: &str, name: &str, required: &[&str], properties: Value) -> Value {
    let mut properties = properties.as_object().cloned().unwrap_or_default();
    properties.insert(tag.into(), json!({"const": name}));
    let mut required: Vec<&str> = required.to_vec();
    required.push(tag);
    object(&required, Value::Object(properties))
}
fn handle() -> Value {
    json!({
        "type": "string",
        "minLength": 1,
        "maxLength": lim::MAX_HANDLE_CHARS,
        "pattern": "^[A-Za-z0-9_-]+$"
    })
}
fn text(max: usize) -> Value {
    json!({"type": "string", "maxLength": max})
}
fn color_text() -> Value {
    json!({"type": "string", "minLength": 7, "maxLength": 7, "pattern": "^#[0-9A-Fa-f]{6}$"})
}
fn vec3() -> Value {
    json!({"type": "array", "items": num(lim::COORD_MM), "minItems": 3, "maxItems": 3})
}

fn connector_choice() -> Value {
    object(
        &["shape", "peg", "sizeMm", "lengthMm", "clearanceMm", "count"],
        json!({
            "shape": choice(&["triangular_prism", "cylinder", "cuboid"]),
            "peg": choice(&["partial", "body"]),
            "sizeMm": num(lim::CONNECTOR_SIZE_MM),
            "lengthMm": num(lim::CONNECTOR_LENGTH_MM),
            "clearanceMm": num(lim::CONNECTOR_CLEARANCE_MM),
            "count": {"oneOf": [
                tagged("kind", "fixed", &["count"], json!({"count": int(lim::CONNECTOR_COUNT)})),
                tagged("kind", "area", &["cm2"], json!({"cm2": num(lim::CONNECTOR_AREA_CM2)})),
                tagged("kind", "coverage", &["percent"],
                    json!({"percent": num(lim::CONNECTOR_COVERAGE_PERCENT)})),
            ]},
            "minWallMm": num(lim::CONNECTOR_MIN_WALL_MM),
            "minSpacingMm": num(lim::CONNECTOR_MIN_SPACING_MM),
        }),
    )
}

fn paint_stroke() -> Value {
    let color = || int(lim::FILAMENT);
    json!({"oneOf": [
        tagged("mode", "height_range", &["color", "zMinMm", "zMaxMm"], json!({
            "color": color(),
            "zMinMm": num(lim::COORD_MM),
            "zMaxMm": num(lim::COORD_MM),
        })),
        tagged("mode", "bucket", &["color", "seed", "normal"], json!({
            "color": color(),
            "seed": vec3(),
            "normal": vec3(),
        })),
        tagged("mode", "smart", &["color", "seed", "normal", "maxEdgeAngleDeg"], json!({
            "color": color(),
            "seed": vec3(),
            "normal": vec3(),
            "maxEdgeAngleDeg": num(lim::PAINT_EDGE_ANGLE_DEG),
        })),
    ]})
}

fn plane() -> Value {
    json!({"oneOf": [
        tagged("kind", "axis", &["axis", "offsetMm"], json!({
            "axis": choice(&["x", "y", "z"]),
            "offsetMm": num(lim::COORD_MM),
        })),
        tagged("kind", "free", &["origin", "normal"], json!({
            "origin": vec3(),
            "normal": vec3(),
        })),
    ]})
}

fn step_variants() -> Vec<Value> {
    vec![
        tagged(
            "op",
            "cut",
            &["planes", "cap", "separatePieces"],
            json!({
                "planes": {"type": "array", "items": plane(), "minItems": 1,
                    "maxItems": lim::MAX_PLANES_PER_CUT},
                "cap": {"type": "boolean"},
                "separatePieces": {"type": "boolean"},
            }),
        ),
        tagged(
            "op",
            "fit",
            &[],
            json!({
                "orientation": choice(&["fixed", "free"]),
                "cutDirections": choice(&["axis_aligned", "arbitrary"]),
                "bedRotation": choice(&["axis_only", "free"]),
                "minWallMm": num(lim::MIN_WALL_MM),
                "minPartMm": num(lim::MIN_PART_MM),
                "maxParts": int(lim::MAX_PARTS),
                "partGapMm": num(lim::PART_GAP_MM),
                "connectors": connector_choice(),
            }),
        ),
        tagged(
            "op",
            "connectors",
            &["run", "connectors"],
            json!({"run": handle(), "connectors": connector_choice()}),
        ),
        tagged(
            "op",
            "repair",
            &["holeFill", "intersections"],
            json!({
                "objectId": {"type": "integer", "minimum": 0},
                "holeFill": choice(&["none", "small", "all"]),
                "intersections": choice(&["keep", "union", "voxel", "union_then_voxel"]),
                "minPartVolumeMm3": num(lim::REPAIR_MIN_PART_VOLUME_MM3),
            }),
        ),
        tagged(
            "op",
            "color_split",
            &["method", "selection"],
            json!({
                "method": choice(&["patch", "interlock", "layer"]),
                "selection": {"oneOf": [
                    tagged("kind", "all", &[], json!({})),
                    tagged("kind", "color", &["filament"], json!({"filament": int(lim::FILAMENT)})),
                ]},
                "inlayDepthMm": num(lim::INLAY_DEPTH_MM),
                "keyDepthMm": num(lim::KEY_DEPTH_MM),
                "keyClearanceMm": num(lim::KEY_CLEARANCE_MM),
                "layerDepthMm": num(lim::LAYER_DEPTH_MM),
                "minWallMm": num(lim::LAYER_MIN_WALL_MM),
                "mergeBelowMm2": num(lim::MERGE_BELOW_MM2),
                "connection": choice(&["auto", "pegs", "rebate", "ribs", "none"]),
            }),
        ),
        tagged(
            "op",
            "paint",
            &["strokes"],
            json!({
                "strokes": {"type": "array", "items": paint_stroke(), "minItems": 1,
                    "maxItems": lim::MAX_PAINT_STROKES},
                "filaments": {"type": "array", "maxItems": lim::MAX_PAINT_FILAMENTS,
                    "items": object(&["filament", "color"], json!({
                        "filament": int(lim::FILAMENT),
                        "color": color_text(),
                    }))},
            }),
        ),
        tagged(
            "op",
            "simplify",
            &["keepPercent"],
            json!({
                "objectId": {"type": "integer", "minimum": 0},
                "keepPercent": num(lim::KEEP_PERCENT),
                "maxError": num(lim::SIMPLIFY_MAX_ERROR_MM),
            }),
        ),
    ]
}

fn step_id() -> Value {
    json!({
        "type": "string",
        "minLength": 1,
        "maxLength": lim::MAX_STEP_ID_CHARS,
        "pattern": "^[a-z0-9_]+$"
    })
}

/// A step variant as a step of a chain takes it: it is named (`id`), may come `after` another
/// step, and a `connectors` step may leave out its `run` (it works on that predecessor).
fn chained(variant: Value) -> Value {
    let Value::Object(mut variant) = variant else {
        return variant;
    };
    let is_connectors = variant["properties"]["op"]["const"] == json!("connectors");
    if let Some(Value::Object(properties)) = variant.get_mut("properties") {
        properties.insert("id".into(), step_id());
        properties.insert("after".into(), step_id());
    }
    if let Some(Value::Array(required)) = variant.get_mut("required") {
        required.push(json!("id"));
        if is_connectors {
            required.retain(|name| name != "run");
        }
    }
    Value::Object(variant)
}

fn steps() -> Value {
    json!({"type": "array", "minItems": 1, "maxItems": lim::MAX_STEPS,
        "items": {"oneOf": step_variants()}})
}

/// The schema of a plan as the JSON an AI has to produce. Values are the plan's own bounds.
pub fn plan_schema() -> Value {
    plan_schema_with(steps())
}

/// The schema of a plan with exactly one step of kind `op` (`cut`, `fit`, `connectors`, `repair`,
/// `color_split`, `paint`, `simplify`): what one proposal tool of the bridge takes. None for another `op`.
pub fn single_step_schema(op: &str) -> Option<Value> {
    let variant = step_variants()
        .into_iter()
        .find(|v| v["properties"]["op"]["const"] == json!(op))?;
    Some(plan_schema_with(
        json!({"type": "array", "minItems": 1, "maxItems": 1, "items": variant}),
    ))
}

/// The schema of a chain: 1 to [`lim::MAX_CHAIN_STEPS`] steps of any kind, each named. `after`
/// may only sit on a `connectors` step that follows a `cut` step; that, that `after` names an
/// earlier step and that no name is used twice cannot be written in a schema, so
/// [`crate::validate_chain`] checks it.
pub fn chain_schema() -> Value {
    let variants: Vec<Value> = step_variants().into_iter().map(chained).collect();
    let mut schema = plan_schema_with(json!({"type": "array", "minItems": 1,
        "maxItems": lim::MAX_CHAIN_STEPS, "items": {"oneOf": variants}}));
    schema["title"] = json!("Splitter AI chain");
    schema["description"] = json!(
        "A chain of up to four steps. `after` is allowed only on a `connectors` step whose \
earlier step is a `cut` step; send every other step as its own proposal after the user has \
approved the one before."
    );
    schema
}

fn plan_schema_with(steps: Value) -> Value {
    let mut root = Map::new();
    root.insert(
        "$schema".into(),
        json!("https://json-schema.org/draft/2020-12/schema"),
    );
    root.insert("title".into(), json!("Splitter AI plan"));
    let body = object(
        &["schemaVersion", "model", "steps"],
        json!({
            "schemaVersion": {"const": crate::PLAN_SCHEMA_VERSION},
            "model": handle(),
            "printer": handle(),
            "title": text(lim::MAX_TITLE_CHARS),
            "rationale": text(lim::MAX_RATIONALE_CHARS),
            "steps": steps,
        }),
    );
    if let Value::Object(body) = body {
        root.extend(body);
    }
    Value::Object(root)
}

#[cfg(test)]
mod single_step_tests {
    use super::*;

    #[test]
    fn single_step_schemas_hold_one_variant_and_one_step() {
        for op in [
            "cut",
            "fit",
            "connectors",
            "repair",
            "color_split",
            "paint",
            "simplify",
        ] {
            let schema = single_step_schema(op).unwrap();
            let steps = &schema["properties"]["steps"];
            assert_eq!(steps["maxItems"], json!(1));
            assert_eq!(steps["items"]["properties"]["op"]["const"], json!(op));
            assert_eq!(schema["additionalProperties"], json!(false));
        }
        assert!(single_step_schema("delete_everything").is_none());
        assert_eq!(
            plan_schema()["properties"]["steps"]["maxItems"],
            json!(lim::MAX_STEPS)
        );
    }
}

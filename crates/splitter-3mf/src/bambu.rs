//! Bambu Studio / OrcaSlicer project data: `Metadata/model_settings.config`, plates, filaments.
//! Also the PrusaSlicer object configuration (`Metadata/Slic3r_PE_model.config`).

use crate::json::Json;
use crate::transform::Transform;
use crate::xml::{XmlElement, XmlNode};

pub const MODEL_SETTINGS: &str = "Metadata/model_settings.config";
pub const PROJECT_SETTINGS: &str = "Metadata/project_settings.config";
pub const SLICE_INFO: &str = "Metadata/slice_info.config";
pub const CUT_INFORMATION: &str = "Metadata/cut_information.xml";
pub const PRUSA_MODEL_CONFIG: &str = "Metadata/Slic3r_PE_model.config";
pub const PRUSA_CONFIG: &str = "Metadata/Slic3r_PE.config";

/// Value of `<metadata key="..." value="..."/>` below an element.
pub fn meta<'a>(el: &'a XmlElement, key: &str) -> Option<&'a str> {
    el.elements_named("metadata")
        .find(|m| m.attr("key") == Some(key))
        .and_then(|m| m.attr("value"))
}

/// Sets or adds `<metadata key value>`; new entries go before the first non-metadata child.
pub fn set_meta(el: &mut XmlElement, key: &str, value: &str) {
    for m in el.elements_mut() {
        if m.name == "metadata" && m.attr("key") == Some(key) {
            m.set_attr("value", value);
            return;
        }
    }
    let pos = el
        .children
        .iter()
        .position(|c| !matches!(c, XmlNode::Element(e) if e.name == "metadata"))
        .unwrap_or(el.children.len());
    el.children.insert(
        pos,
        XmlNode::Element(
            XmlElement::new("metadata")
                .with("key", key)
                .with("value", value),
        ),
    );
}

fn metas(el: &XmlElement) -> Vec<(String, String)> {
    el.elements_named("metadata")
        .filter_map(|m| {
            Some((
                m.attr("key")?.to_owned(),
                m.attr("value").unwrap_or_default().to_owned(),
            ))
        })
        .collect()
}

fn num(s: Option<&str>) -> Option<u32> {
    s.and_then(|v| v.trim().parse().ok())
}

/// Settings of one part (volume) of an object.
#[derive(Debug, Clone, PartialEq)]
pub struct PartSettings {
    /// Object id inside the sub-model part.
    pub id: u32,
    /// `normal_part`, `negative_part`, `modifier_part`, `support_blocker`, `support_enforcer`.
    pub subtype: String,
    pub name: Option<String>,
    pub extruder: Option<u32>,
    pub matrix: Option<Transform>,
    pub metadata: Vec<(String, String)>,
}

/// Settings of one object of the root model.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectSettings {
    pub id: u32,
    pub name: Option<String>,
    pub extruder: Option<u32>,
    pub metadata: Vec<(String, String)>,
    pub parts: Vec<PartSettings>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlateInstance {
    pub object_id: u32,
    pub instance_id: u32,
    pub identify_id: Option<u32>,
}

/// One build plate.
#[derive(Debug, Clone, PartialEq)]
pub struct Plate {
    /// 1-based plate number (`plater_id`).
    pub id: u32,
    pub name: String,
    pub locked: bool,
    pub instances: Vec<PlateInstance>,
    /// All plate metadata (thumbnail files, gcode file, ...), in order.
    pub metadata: Vec<(String, String)>,
}

/// Position of an object instance in the assembly view.
#[derive(Debug, Clone, PartialEq)]
pub struct AssembleItem {
    pub object_id: u32,
    pub instance_id: u32,
    pub transform: Option<Transform>,
    pub offset: Option<String>,
}

/// Typed view of `model_settings.config`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelSettings {
    pub objects: Vec<ObjectSettings>,
    pub plates: Vec<Plate>,
    pub assemble: Vec<AssembleItem>,
}

impl ModelSettings {
    pub fn from_xml(root: &XmlElement) -> Self {
        let mut s = ModelSettings::default();
        for el in root.elements() {
            match el.name.as_str() {
                "object" => {
                    let Some(id) = num(el.attr("id")) else {
                        continue;
                    };
                    let parts = el
                        .elements_named("part")
                        .filter_map(|p| {
                            Some(PartSettings {
                                id: num(p.attr("id"))?,
                                subtype: p.attr("subtype").unwrap_or("normal_part").to_owned(),
                                name: meta(p, "name").map(str::to_owned),
                                extruder: num(meta(p, "extruder")),
                                matrix: meta(p, "matrix")
                                    .and_then(|m| Transform::parse_matrix4(m).ok()),
                                metadata: metas(p),
                            })
                        })
                        .collect();
                    s.objects.push(ObjectSettings {
                        id,
                        name: meta(el, "name").map(str::to_owned),
                        extruder: num(meta(el, "extruder")),
                        metadata: metas(el),
                        parts,
                    });
                }
                "plate" => {
                    let instances = el
                        .elements_named("model_instance")
                        .filter_map(|i| {
                            Some(PlateInstance {
                                object_id: num(meta(i, "object_id"))?,
                                instance_id: num(meta(i, "instance_id")).unwrap_or(0),
                                identify_id: num(meta(i, "identify_id")),
                            })
                        })
                        .collect();
                    s.plates.push(Plate {
                        id: num(meta(el, "plater_id")).unwrap_or(s.plates.len() as u32 + 1),
                        name: meta(el, "plater_name").unwrap_or_default().to_owned(),
                        locked: meta(el, "locked") == Some("true"),
                        instances,
                        metadata: metas(el),
                    });
                }
                "assemble" => {
                    for a in el.elements_named("assemble_item") {
                        let Some(object_id) = num(a.attr("object_id")) else {
                            continue;
                        };
                        s.assemble.push(AssembleItem {
                            object_id,
                            instance_id: num(a.attr("instance_id")).unwrap_or(0),
                            transform: a.attr("transform").and_then(|t| Transform::parse(t).ok()),
                            offset: a.attr("offset").map(str::to_owned),
                        });
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn object(&self, id: u32) -> Option<&ObjectSettings> {
        self.objects.iter().find(|o| o.id == id)
    }

    /// Plate number of an object instance.
    pub fn plate_of(&self, object_id: u32, instance_id: u32) -> Option<u32> {
        self.plates
            .iter()
            .find(|p| {
                p.instances
                    .iter()
                    .any(|i| i.object_id == object_id && i.instance_id == instance_id)
            })
            .map(|p| p.id)
    }
}

/// One filament slot of the project.
#[derive(Debug, Clone, PartialEq)]
pub struct Filament {
    /// 1-based filament number as used by `extruder` and by paint states.
    pub index: u32,
    /// `#RRGGBB` or `#RRGGBBAA`.
    pub colour: Option<String>,
    pub material: Option<String>,
    pub settings_id: Option<String>,
}

fn string_list(v: Option<&Json>) -> Vec<String> {
    match v {
        Some(Json::Array(a)) => a
            .iter()
            .map(|x| x.as_str().unwrap_or_default().to_owned())
            .collect(),
        // PrusaSlicer writes `a;b;c` in an INI file; callers split before.
        Some(Json::String(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

/// Filaments from Bambu/Orca `project_settings.config` (JSON).
pub fn filaments_from_project_settings(json: &Json) -> Vec<Filament> {
    let colours = string_list(json.get("filament_colour"));
    let types = string_list(json.get("filament_type"));
    let ids = string_list(json.get("filament_settings_id"));
    let n = colours.len().max(types.len()).max(ids.len());
    (0..n)
        .map(|i| Filament {
            index: i as u32 + 1,
            colour: colours.get(i).filter(|s| !s.is_empty()).cloned(),
            material: types.get(i).filter(|s| !s.is_empty()).cloned(),
            settings_id: ids.get(i).filter(|s| !s.is_empty()).cloned(),
        })
        .collect()
}

/// Filaments from the PrusaSlicer INI text (`; key = a;b;c` lines of `Slic3r_PE.config`).
pub fn filaments_from_prusa_config(text: &str) -> Vec<Filament> {
    let value = |key: &str| -> Vec<String> {
        text.lines()
            .filter_map(|l| l.trim_start_matches(';').trim().strip_prefix(key))
            .filter_map(|rest| rest.trim_start().strip_prefix('='))
            .map(|v| {
                v.trim()
                    .split(';')
                    .map(|s| s.trim().trim_matches('"').to_owned())
                    .collect()
            })
            .next()
            .unwrap_or_default()
    };
    let colours = value("extruder_colour");
    let fil_colours = value("filament_colour");
    let types = value("filament_type");
    let ids = value("filament_settings_id");
    let n = colours.len().max(fil_colours.len()).max(types.len());
    (0..n)
        .map(|i| Filament {
            index: i as u32 + 1,
            colour: colours
                .get(i)
                .filter(|s| !s.is_empty())
                .or_else(|| fil_colours.get(i).filter(|s| !s.is_empty()))
                .cloned(),
            material: types.get(i).filter(|s| !s.is_empty()).cloned(),
            settings_id: ids.get(i).filter(|s| !s.is_empty()).cloned(),
        })
        .collect()
}

/// Size of the print bed `(width, depth)` in mm from `printable_area` (`["0x0","256x0","256x256","0x256"]`).
pub fn bed_size(json: &Json) -> Option<(f64, f64)> {
    let pts: Vec<(f64, f64)> = json
        .get("printable_area")?
        .as_array()?
        .iter()
        .filter_map(|p| {
            let (x, y) = p.as_str()?.split_once('x')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect();
    if pts.len() < 3 {
        return None;
    }
    let (mut lo, mut hi) = (pts[0], pts[0]);
    for p in &pts {
        lo = (lo.0.min(p.0), lo.1.min(p.1));
        hi = (hi.0.max(p.0), hi.1.max(p.1));
    }
    let size = (hi.0 - lo.0, hi.1 - lo.1);
    (size.0 > 0.0 && size.1 > 0.0 && size.0.is_finite() && size.1.is_finite()).then_some(size)
}

/// Where Bambu Studio and OrcaSlicer put the plates in world coordinates: a grid with a gap of
/// one fifth of the bed size, filled row by row, rows growing towards −Y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlateGrid {
    pub bed: (f64, f64),
    pub plate_count: u32,
}

impl PlateGrid {
    pub const GAP: f64 = 0.2;

    pub fn columns(&self) -> u32 {
        let v = (self.plate_count.max(1) as f64).sqrt();
        let r = v.round();
        (if v > r { r + 1.0 } else { r }) as u32
    }

    /// World position of the plate's origin corner (plate numbers are 1-based).
    pub fn origin(&self, plate: u32) -> [f64; 2] {
        let cols = self.columns().max(1);
        let i = plate.saturating_sub(1);
        let (row, col) = (i / cols, i % cols);
        [
            col as f64 * self.bed.0 * (1.0 + Self::GAP),
            -(row as f64) * self.bed.1 * (1.0 + Self::GAP),
        ]
    }

    /// World position of the plate centre.
    pub fn center(&self, plate: u32) -> [f64; 2] {
        let o = self.origin(plate);
        [o[0] + self.bed.0 / 2.0, o[1] + self.bed.1 / 2.0]
    }

    /// The plate whose area (including half of the gap) contains the point.
    pub fn plate_at(&self, p: [f64; 2]) -> Option<u32> {
        (1..=self.plate_count.max(1)).find(|&n| {
            let o = self.origin(n);
            let (gx, gy) = (self.bed.0 * Self::GAP / 2.0, self.bed.1 * Self::GAP / 2.0);
            p[0] >= o[0] - gx
                && p[0] < o[0] + self.bed.0 + gx
                && p[1] >= o[1] - gy
                && p[1] < o[1] + self.bed.1 + gy
        })
    }
}

/// One volume of a PrusaSlicer object: a triangle range of the object's mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct PrusaVolume {
    pub first_triangle: u32,
    pub last_triangle: u32,
    pub name: Option<String>,
    /// `ModelPart`, `ParameterModifier`, `NegativeVolume`, `SupportBlocker`, `SupportEnforcer`.
    pub volume_type: String,
    pub extruder: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PrusaObject {
    pub id: u32,
    pub name: Option<String>,
    pub extruder: Option<u32>,
    pub volumes: Vec<PrusaVolume>,
}

/// Typed view of `Slic3r_PE_model.config`.
pub fn prusa_objects(root: &XmlElement) -> Vec<PrusaObject> {
    root.elements_named("object")
        .filter_map(|o| {
            let volumes = o
                .elements_named("volume")
                .filter_map(|v| {
                    Some(PrusaVolume {
                        first_triangle: num(v.attr("firstid"))?,
                        last_triangle: num(v.attr("lastid"))?,
                        name: meta(v, "name").map(str::to_owned),
                        volume_type: match (meta(v, "volume_type"), meta(v, "modifier")) {
                            (Some(t), _) => t.to_owned(),
                            (None, Some("1")) => "ParameterModifier".to_owned(),
                            _ => "ModelPart".to_owned(),
                        },
                        extruder: num(meta(v, "extruder")),
                    })
                })
                .collect();
            Some(PrusaObject {
                id: num(o.attr("id"))?,
                name: meta(o, "name").map(str::to_owned),
                extruder: num(meta(o, "extruder")),
                volumes,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plate_grid_matches_slicer_layout() {
        let g = |n| PlateGrid {
            bed: (256.0, 256.0),
            plate_count: n,
        };
        assert_eq!(
            (1..=10).map(|n| g(n).columns()).collect::<Vec<_>>(),
            vec![1, 2, 2, 2, 3, 3, 3, 3, 3, 4]
        );
        assert_eq!(g(4).origin(1), [0.0, 0.0]);
        assert_eq!(g(4).origin(2), [307.2, 0.0]);
        assert_eq!(g(4).origin(3), [0.0, -307.2]);
        assert_eq!(g(4).plate_at([400.0, -200.0]), Some(4));
        assert_eq!(g(4).plate_at([128.0, 128.0]), Some(1));
    }

    #[test]
    fn settings_helpers() {
        let mut o = XmlElement::new("object").with("id", "2");
        set_meta(&mut o, "name", "Cube");
        o.push(XmlElement::new("part").with("id", "1"));
        set_meta(&mut o, "extruder", "3");
        set_meta(&mut o, "name", "Würfel");
        assert_eq!(meta(&o, "name"), Some("Würfel"));
        assert_eq!(
            o.elements().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            vec!["metadata", "metadata", "part"]
        );
        let json = Json::parse(r##"{"filament_colour":["#FFFFFF","#00AE42"],"filament_type":["PLA","PETG"],"printable_area":["0x0","180x0","180x180","0x180"]}"##).unwrap();
        let f = filaments_from_project_settings(&json);
        assert_eq!(
            (f.len(), f[1].colour.as_deref(), f[1].material.as_deref()),
            (2, Some("#00AE42"), Some("PETG"))
        );
        assert_eq!(bed_size(&json), Some((180.0, 180.0)));
        let ini = "; extruder_colour = #FF8000;#DB5182\n; filament_type = PLA;PLA\n";
        assert_eq!(
            filaments_from_prusa_config(ini)[1].colour.as_deref(),
            Some("#DB5182")
        );
    }
}

/// Filament use of one sliced plate.
#[derive(Debug, Clone, PartialEq)]
pub struct SlicedFilament {
    pub id: u32,
    pub material: Option<String>,
    pub colour: Option<String>,
    pub used_m: Option<f64>,
    pub used_g: Option<f64>,
}

/// Slice result of one plate from `Metadata/slice_info.config`.
#[derive(Debug, Clone, PartialEq)]
pub struct SlicedPlate {
    pub index: u32,
    /// Predicted print time in seconds.
    pub prediction_s: Option<f64>,
    pub weight_g: Option<f64>,
    pub filaments: Vec<SlicedFilament>,
    /// `(identify_id, name, skipped)` of the objects on the plate.
    pub objects: Vec<(Option<u32>, String, bool)>,
}

/// Typed view of `slice_info.config`: one entry per sliced plate (empty for unsliced projects).
pub fn sliced_plates(root: &XmlElement) -> Vec<SlicedPlate> {
    let f = |s: Option<&str>| {
        s.and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    root.elements_named("plate")
        .map(|p| SlicedPlate {
            index: num(meta(p, "index")).unwrap_or(0),
            prediction_s: f(meta(p, "prediction")),
            weight_g: f(meta(p, "weight")),
            filaments: p
                .elements_named("filament")
                .map(|x| SlicedFilament {
                    id: num(x.attr("id")).unwrap_or(0),
                    material: x.attr("type").map(str::to_owned),
                    colour: x.attr("color").map(str::to_owned),
                    used_m: f(x.attr("used_m")),
                    used_g: f(x.attr("used_g")),
                })
                .collect(),
            objects: p
                .elements_named("object")
                .map(|o| {
                    (
                        num(o.attr("identify_id")),
                        o.attr("name").unwrap_or_default().to_owned(),
                        o.attr("skipped") == Some("true"),
                    )
                })
                .collect(),
        })
        .collect()
}

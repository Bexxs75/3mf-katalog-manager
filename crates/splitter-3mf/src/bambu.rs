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

/// Settings that hold one entry (or one group of entries) per filament slot besides the
/// `filament_*` keys: the filament options of Bambu Studio 02.09 (`s_Preset_filament_options` in
/// `Preset.cpp`) and the ones this list had before. A list that is not grown makes the Bambu Studio
/// command line crash on a project with an added filament (seen with 02.09.02.62).
const FILAMENT_LISTS: &[&str] = &[
    "activate_air_filtration",
    "additional_cooling_fan_speed",
    "additional_fan_full_speed_layer",
    "bed_type",
    "chamber_temperatures",
    "circle_compensation_speed",
    "close_additional_fan_first_x_layers",
    "close_fan_the_first_x_layers",
    "close_optional_fan_first_x_layers",
    "compatible_printers",
    "compatible_printers_condition",
    "compatible_prints",
    "compatible_prints_condition",
    "complete_print_exhaust_fan_speed",
    "cool_plate_temp",
    "cool_plate_temp_initial_layer",
    "cooling_perimeter_transition_distance",
    "cooling_slowdown_logic",
    "counter_coef_1",
    "counter_coef_2",
    "counter_coef_3",
    "counter_limit_max",
    "counter_limit_min",
    "default_filament_colour",
    "diameter_limit",
    "during_print_exhaust_fan_speed",
    "effect_plate_temp",
    "effect_plate_temp_initial_layer",
    "enable_overhang_bridge_fan",
    "enable_pressure_advance",
    "eng_plate_temp",
    "eng_plate_temp_initial_layer",
    "fan_cooling_layer_time",
    "fan_max_speed",
    "fan_min_speed",
    "filament_adaptive_volumetric_speed",
    "filament_adhesiveness_category",
    "filament_bridge_speed",
    "filament_change_length",
    "filament_change_length_nc",
    "filament_cooling_before_tower",
    "filament_cost",
    "filament_density",
    "filament_deretraction_speed",
    "filament_dev_ams_drying_ams_limitations",
    "filament_dev_ams_drying_heat_distortion_temperature",
    "filament_dev_ams_drying_temperature",
    "filament_dev_ams_drying_time",
    "filament_dev_chamber_drying_bed_temperature",
    "filament_dev_chamber_drying_time",
    "filament_dev_drying_cooling_temperature",
    "filament_dev_drying_softening_temperature",
    "filament_diameter",
    "filament_enable_overhang_speed",
    "filament_end_gcode",
    "filament_extruder_compatibility",
    "filament_extruder_variant",
    "filament_flow_ratio",
    "filament_flush_temp",
    "filament_flush_temp_fast",
    "filament_flush_volumetric_speed",
    "filament_idle_travel_cooling_enabled",
    "filament_ids",
    "filament_is_support",
    "filament_long_retractions_when_cut",
    "filament_max_volumetric_speed",
    "filament_metal_stickiness",
    "filament_minimal_purge_on_wipe_tower",
    "filament_notes",
    "filament_overhang_1_4_speed",
    "filament_overhang_2_4_speed",
    "filament_overhang_3_4_speed",
    "filament_overhang_4_4_speed",
    "filament_overhang_totally_speed",
    "filament_pre_cooling_temperature",
    "filament_pre_cooling_temperature_nc",
    "filament_pre_heating_enabled",
    "filament_preheat_temperature_delta",
    "filament_prime_tower_speed_factor_curve",
    "filament_prime_volume",
    "filament_prime_volume_nc",
    "filament_printable",
    "filament_ramming_travel_time",
    "filament_ramming_travel_time_nc",
    "filament_ramming_volumetric_speed",
    "filament_ramming_volumetric_speed_nc",
    "filament_retract_before_wipe",
    "filament_retract_length_nc",
    "filament_retract_length_toolchange",
    "filament_retract_restart_extra",
    "filament_retract_restart_extra_toolchange",
    "filament_retract_when_changing_layer",
    "filament_retraction_distances_when_cut",
    "filament_retraction_length",
    "filament_retraction_minimum_travel",
    "filament_retraction_speed",
    "filament_scarf_gap",
    "filament_scarf_height",
    "filament_scarf_length",
    "filament_scarf_seam_type",
    "filament_shrink",
    "filament_soluble",
    "filament_start_gcode",
    "filament_tower_interface_pre_extrusion_dist",
    "filament_tower_interface_pre_extrusion_length",
    "filament_tower_interface_print_temp",
    "filament_tower_interface_purge_volume",
    "filament_tower_ironing_area",
    "filament_type",
    "filament_velocity_adaptation_factor",
    "filament_vendor",
    "filament_wipe",
    "filament_wipe_distance",
    "filament_z_hop",
    "filament_z_hop_types",
    "fins_extrude_safe_temp",
    "first_x_layer_fan_speed",
    "first_x_layer_optional_fan_speed",
    "first_x_layer_part_fan_speed",
    "full_fan_speed_layer",
    "hole_coef_1",
    "hole_coef_2",
    "hole_coef_3",
    "hole_limit_max",
    "hole_limit_min",
    "hot_plate_temp",
    "hot_plate_temp_initial_layer",
    "impact_strength_z",
    "inherits",
    "ironing_fan_speed",
    "long_retractions_when_ec",
    "min_temperature_when_ec",
    "no_slow_down_for_cooling_on_outwalls",
    "nozzle_temperature",
    "nozzle_temperature_initial_layer",
    "nozzle_temperature_range_high",
    "nozzle_temperature_range_low",
    "optional_cooling_fan_speed",
    "optional_fan_full_speed_layer",
    "overhang_fan_speed",
    "overhang_fan_threshold",
    "overhang_threshold_participating_cooling",
    "override_process_overhang_speed",
    "pre_start_fan_time",
    "pressure_advance",
    "reduce_fan_stop_start_freq",
    "required_nozzle_HRC",
    "retraction_distances_when_ec",
    "slow_down_for_layer_cooling",
    "slow_down_layer_time",
    "slow_down_min_speed",
    "supertack_plate_temp",
    "supertack_plate_temp_initial_layer",
    "temperature_vitrification",
    "textured_cool_plate_temp",
    "textured_cool_plate_temp_initial_layer",
    "textured_plate_temp",
    "textured_plate_temp_initial_layer",
    "volumetric_speed_coefficients",
];

fn like(sample: &Json, text: String) -> Json {
    match sample {
        Json::Number(_) => text.parse().map(Json::Number).unwrap_or(Json::String(text)),
        _ => Json::String(text),
    }
}

/// Sets filament colours in a Bambu/Orca `project_settings.config`: `filament_colour` grows to the
/// highest slot, every per-filament list (one entry or one group of entries per filament) grows
/// with copies of the last filament's entries and
/// the flush matrix and vector get the matching size. Returns `false` when the settings have no
/// `filament_colour` list.
pub fn set_filament_colours(json: &mut Json, colours: &[(u32, String)]) -> bool {
    let Json::Object(members) = json else {
        return false;
    };
    let old = match members.iter().find(|(k, _)| k == "filament_colour") {
        Some((_, Json::Array(a))) if !a.is_empty() => a.len(),
        _ => return false,
    };
    let new = colours
        .iter()
        .map(|(n, _)| *n as usize)
        .max()
        .unwrap_or(0)
        .max(old);
    if new > old {
        for (key, value) in members.iter_mut() {
            let Json::Array(list) = value else { continue };
            if key == "flush_volumes_matrix" && list.len() == old * old {
                let sample = list[0].clone();
                let fill = (0..old * old)
                    .filter(|i| i / old != i % old)
                    .filter_map(|i| list[i].as_f64())
                    .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))))
                    .unwrap_or(280.0);
                let (fill, zero) = (format!("{fill}"), "0".to_owned());
                let mut grown = Vec::with_capacity(new * new);
                for r in 0..new {
                    for c in 0..new {
                        grown.push(if r < old && c < old {
                            list[r * old + c].clone()
                        } else if r == c {
                            like(&sample, zero.clone())
                        } else {
                            like(&sample, fill.clone())
                        });
                    }
                }
                *list = grown;
            } else if key == "flush_volumes_vector" && list.len() == old * 2 {
                let pair = [list[old * 2 - 2].clone(), list[old * 2 - 1].clone()];
                for _ in old..new {
                    list.extend(pair.iter().cloned());
                }
            } else if key == "filament_self_index" && list.len() == old {
                // Bambu numbers the slots itself: 1, 2, 3 …
                let sample = list[0].clone();
                *list = (1..=new).map(|n| like(&sample, n.to_string())).collect();
            } else if (key == "different_settings_to_system" || key == "inherits_group")
                && list.len() == old + 2
            {
                // One entry for the process, one per filament, one for the printer.
                let entry = list[old].clone();
                for _ in old..new {
                    list.insert(list.len() - 1, entry.clone());
                }
            } else if !list.is_empty()
                && list.len() % old == 0
                && (key.starts_with("filament_") || FILAMENT_LISTS.contains(&key.as_str()))
            {
                // One entry per filament, or a group of them (Bambu's AMS drying lists hold 4
                // or 8 values per filament): the last filament's entries are copied.
                let group = list.len() / old;
                let last: Vec<Json> = list[list.len() - group..].to_vec();
                for _ in old..new {
                    list.extend(last.iter().cloned());
                }
            }
        }
    }
    for (n, colour) in colours {
        if *n == 0 {
            continue;
        }
        if let Some((_, Json::Array(list))) =
            members.iter_mut().find(|(k, _)| k == "filament_colour")
        {
            list[*n as usize - 1] = Json::String(colour.to_ascii_uppercase());
        }
    }
    true
}

/// Colour of a slot the caller left out when a new filament list is made (the slicers' white).
const NEW_SLOT_COLOUR: &str = "#FFFFFF";

/// A new `project_settings.config` for a file without one: only the filament list (colour and
/// material per slot), slots 1 to the highest one named. Readers that know the Bambu/Orca
/// layout (this crate, the catalog) then show the paint in its colours. It holds no printer or
/// process settings on purpose: those belong to the user's slicer, not to a painted model.
pub fn new_filament_settings(colours: &[(u32, String)]) -> Json {
    let slots = colours.iter().map(|(n, _)| *n).max().unwrap_or(0).max(1);
    let colour_of = |slot: u32| {
        colours
            .iter()
            .rev()
            .find(|(n, _)| *n == slot)
            .map_or(NEW_SLOT_COLOUR.to_owned(), |(_, c)| c.to_ascii_uppercase())
    };
    let list = |value: &dyn Fn(u32) -> String| {
        Json::Array((1..=slots).map(|n| Json::String(value(n))).collect())
    };
    Json::Object(vec![
        ("from".into(), Json::String("project".into())),
        ("name".into(), Json::String("project_settings".into())),
        ("filament_colour".into(), list(&colour_of)),
        ("filament_type".into(), list(&|_| "PLA".to_owned())),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_filament_settings_cover_every_slot() {
        let json = new_filament_settings(&[(3, "#1e88e5".into()), (1, "#d9d9d9".into())]);
        let f = filaments_from_project_settings(&json);
        assert_eq!(f.len(), 3);
        assert_eq!(f[0].colour.as_deref(), Some("#D9D9D9"));
        assert_eq!(f[1].colour.as_deref(), Some("#FFFFFF"));
        assert_eq!(f[2].colour.as_deref(), Some("#1E88E5"));
        assert_eq!(f[2].material.as_deref(), Some("PLA"));
        // the list grows like any project list afterwards
        let mut json = json;
        assert!(set_filament_colours(&mut json, &[(4, "#000000".into())]));
        assert_eq!(filaments_from_project_settings(&json).len(), 4);
    }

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
    fn filament_colours_grow_lists_and_flush_matrix() {
        let mut json = Json::parse(r##"{"filament_colour":["#FFFFFF"],"filament_type":["PLA"],"nozzle_temperature":["220"],"flush_volumes_matrix":["0"],"flush_volumes_vector":["140","140"],"printable_area":["0x0","180x0","180x180","0x180"],"nozzle_diameter":["0.4"],"filament_settings_id":["A"],"filament_self_index":["1"],"filament_dev_ams_drying_time":["8","12"],"volumetric_speed_coefficients":["0 0"],"different_settings_to_system":["p","f1","m"]}"##).unwrap();
        assert!(set_filament_colours(&mut json, &[(3, "#1e88e5".into())]));
        fn len(json: &Json, k: &str) -> usize {
            json.get(k).unwrap().as_array().unwrap().len()
        }
        assert_eq!(len(&json, "filament_colour"), 3);
        assert_eq!(len(&json, "filament_type"), 3);
        assert_eq!(len(&json, "filament_settings_id"), 3);
        assert_eq!(len(&json, "nozzle_temperature"), 3);
        assert_eq!(len(&json, "flush_volumes_matrix"), 9);
        assert_eq!(len(&json, "flush_volumes_vector"), 6);
        assert_eq!(len(&json, "nozzle_diameter"), 1);
        assert_eq!(len(&json, "printable_area"), 4);
        // Lists Bambu Studio's command line crashes on when they stay short.
        let texts = |k: &str| -> Vec<String> {
            json.get(k)
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(texts("filament_self_index"), ["1", "2", "3"]);
        assert_eq!(
            texts("filament_dev_ams_drying_time"),
            ["8", "12", "8", "12", "8", "12"]
        );
        assert_eq!(texts("volumetric_speed_coefficients").len(), 3);
        assert_eq!(
            texts("different_settings_to_system"),
            ["p", "f1", "f1", "f1", "m"]
        );
        let m: Vec<_> = json
            .get("flush_volumes_matrix")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(m, ["0", "280", "280", "280", "0", "280", "280", "280", "0"]);
        let f = filaments_from_project_settings(&json);
        assert_eq!(f[2].colour.as_deref(), Some("#1E88E5"));
        assert_eq!(f[1].colour.as_deref(), Some("#FFFFFF"));
        // existing slot: only the colour changes
        assert!(set_filament_colours(&mut json, &[(1, "#000000".into())]));
        assert_eq!(len(&json, "filament_colour"), 3);
        assert_eq!(len(&json, "flush_volumes_matrix"), 9);
        assert!(!set_filament_colours(
            &mut Json::parse("{}").unwrap(),
            &[(1, "#000000".into())]
        ));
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

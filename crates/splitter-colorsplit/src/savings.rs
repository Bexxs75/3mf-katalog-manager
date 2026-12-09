//! What does splitting save? A plain calculation, no slicing.
//!
//! *Before*: the model printed in one piece with filament changes. *After*: every part
//! printed in its own colour without changes. All assumptions are parameters
//! ([`SavingsParams`]); the README lists them and what the estimate leaves out.

use splitter_mesh::Mesh;

use crate::split::ColorPart;

#[derive(Debug, Clone, PartialEq)]
pub struct SavingsParams {
    /// Layer height in mm.
    pub layer_height: f64,
    /// Filament density in g/cm³ (PLA 1.24).
    pub density: f64,
    /// Thickness of the solid skin (walls, top and bottom) in mm.
    pub shell_thickness: f64,
    /// Infill density of the volume under the skin (0..1).
    pub infill: f64,
    /// Average volume flow over the whole print in mm³/s (travel and slow-downs included).
    pub flow: f64,
    /// Time per filament change in seconds (unload, load, purge).
    pub change_time: f64,
    /// Filament purged per change in mm³.
    pub purge_volume: f64,
    /// Prime tower volume per layer that has a change, in mm³.
    pub tower_volume_per_layer: f64,
    /// Filament price per kg.
    pub price_per_kg: f64,
}

impl Default for SavingsParams {
    fn default() -> Self {
        Self {
            layer_height: 0.2,
            density: 1.24,
            shell_thickness: 0.8,
            infill: 0.15,
            flow: 8.0,
            change_time: 90.0,
            purge_volume: 300.0,
            tower_volume_per_layer: 40.0,
            price_per_kg: 20.0,
        }
    }
}

/// Which colours occur at which height.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayerProfile {
    pub z_min: f64,
    pub layer_height: f64,
    /// Colours whose surface reaches into each layer, ascending. Layer `k` spans
    /// `z_min + k * layer_height ..`.
    pub layers: Vec<Vec<u32>>,
}

impl LayerProfile {
    /// Layers with more than one colour.
    pub fn multicolor_layers(&self) -> usize {
        self.layers.iter().filter(|l| l.len() > 1).count()
    }

    /// Estimated filament changes when printing in one piece: every layer needs one change
    /// less than it has colours, plus one between layers that share no colour. (A slicer
    /// starts a layer with the filament that is loaded if the layer uses it.)
    pub fn filament_changes(&self) -> usize {
        let mut changes = 0;
        let mut prev: Option<&Vec<u32>> = None;
        for layer in self.layers.iter().filter(|l| !l.is_empty()) {
            changes += layer.len() - 1;
            if let Some(p) = prev {
                if !p.iter().any(|c| layer.contains(c)) {
                    changes += 1;
                }
            }
            prev = Some(layer);
        }
        changes
    }
}

/// Colours per layer from the height range of the painted surface. `colors` holds one colour
/// per triangle (e.g. `Islands::colors`). A colour counts for a layer if one of its triangles
/// reaches into it; how deep the slicer lets paint go into the body is not modelled.
pub fn color_layer_profile(mesh: &Mesh, colors: &[u32], layer_height: f64) -> LayerProfile {
    let h = if layer_height > 0.0 {
        layer_height
    } else {
        0.2
    };
    let Some((lo, hi)) = mesh.bounding_box() else {
        return LayerProfile {
            layer_height: h,
            ..Default::default()
        };
    };
    let z0 = lo[2];
    let span = (((hi[2] - z0) / h) - 1e-9).ceil().max(1.0);
    let mut ids: Vec<u32> = colors.to_vec();
    ids.sort_unstable();
    ids.dedup();
    const MAX_LAYERS: usize = 100_000;
    const MAX_CELLS: usize = 20_000_000;
    if !span.is_finite() || span > MAX_LAYERS as f64
        || ids.len().saturating_mul(span as usize + 1) > MAX_CELLS {
        return LayerProfile { z_min: z0, layer_height: h, ..Default::default() };
    }
    let n = span as usize;
    // Difference array per colour.
    let mut diff: Vec<Vec<i32>> = vec![vec![0; n + 1]; ids.len()];
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let Some(&c) = colors.get(t) else { break };
        let Ok(ci) = ids.binary_search(&c) else {
            continue;
        };
        let zs = tri.map(|v| mesh.positions[v as usize][2]);
        let (a, b) = (zs[0].min(zs[1]).min(zs[2]), zs[0].max(zs[1]).max(zs[2]));
        let first = (((a - z0) / h).floor().max(0.0) as usize).min(n - 1);
        // A triangle that ends exactly on a layer border does not reach into the next layer.
        let last = ((((b - z0) / h) - 1e-9).floor().max(first as f64) as usize).min(n - 1);
        diff[ci][first] += 1;
        diff[ci][last + 1] -= 1;
    }
    let mut layers: Vec<Vec<u32>> = vec![Vec::new(); n];
    for (ci, d) in diff.iter().enumerate() {
        let mut open = 0;
        for k in 0..n {
            open += d[k];
            if open > 0 {
                layers[k].push(ids[ci]);
            }
        }
    }
    LayerProfile {
        z_min: z0,
        layer_height: h,
        layers,
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PrintEstimate {
    pub filament_changes: usize,
    /// Seconds.
    pub print_time: f64,
    /// Filament in the model, grams.
    pub model_filament: f64,
    /// Purge and prime tower, grams.
    pub waste_filament: f64,
    /// Price of model plus waste.
    pub cost: f64,
}

impl PrintEstimate {
    pub fn total_filament(&self) -> f64 {
        self.model_filament + self.waste_filament
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColorUsage {
    pub color: u32,
    pub parts: usize,
    /// Solid volume of the parts in mm³.
    pub volume: f64,
    /// Filament for the parts in grams.
    pub filament: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SavingsEstimate {
    pub layers: usize,
    pub multicolor_layers: usize,
    /// Printed in one piece with filament changes.
    pub before: PrintEstimate,
    /// Printed as single-colour parts.
    pub after: PrintEstimate,
    /// Per colour after the split, ascending by colour.
    pub per_color: Vec<ColorUsage>,
    /// Build plates after the split if every colour gets its own.
    pub plates: usize,
    pub saved_time: f64,
    pub saved_filament: f64,
    pub saved_cost: f64,
    pub saved_changes: usize,
}

/// Printed volume of a solid: a skin of `shell_thickness` under its surface, infill inside.
fn printed_volume(volume: f64, area: f64, p: &SavingsParams) -> f64 {
    let v = volume.abs();
    let skin = (area * p.shell_thickness.max(0.0)).min(v);
    skin + (v - skin) * p.infill.clamp(0.0, 1.0)
}

/// Estimates what the split saves.
///
/// `mesh` and `colors` (one per triangle) describe the model before, `parts` the result of
/// [`crate::split_by_color`]. Without parts (`&[]`) the "after" side is estimated from the
/// unsplit model: same volume, shared out by the colours' surface areas.
pub fn estimate_savings(
    mesh: &Mesh,
    colors: &[u32],
    parts: &[ColorPart],
    params: &SavingsParams,
) -> SavingsEstimate {
    let grams = |mm3: f64| mm3 * params.density / 1000.0;
    let flow = if params.flow > 0.0 { params.flow } else { 8.0 };
    let profile = color_layer_profile(mesh, colors, params.layer_height);
    let changes = profile.filament_changes();
    let multi = profile.multicolor_layers();

    let total_volume = mesh.signed_volume().abs();
    let total_area = mesh.surface_area();
    let model_before = printed_volume(total_volume, total_area, params);
    let waste = changes as f64 * params.purge_volume + multi as f64 * params.tower_volume_per_layer;
    let before = PrintEstimate {
        filament_changes: changes,
        print_time: (model_before + multi as f64 * params.tower_volume_per_layer) / flow
            + changes as f64 * params.change_time,
        model_filament: grams(model_before),
        waste_filament: grams(waste),
        cost: grams(model_before + waste) * params.price_per_kg / 1000.0,
    };

    let mut per_color: Vec<ColorUsage> = Vec::new();
    let mut add = |color: u32, volume: f64, printed: f64, parts: usize| match per_color
        .iter_mut()
        .find(|u| u.color == color)
    {
        Some(u) => {
            u.volume += volume;
            u.filament += grams(printed);
            u.parts += parts;
        }
        None => per_color.push(ColorUsage {
            color,
            parts,
            volume,
            filament: grams(printed),
        }),
    };
    if parts.is_empty() {
        let mut areas: Vec<(u32, f64)> = Vec::new();
        for t in 0..mesh.triangles.len().min(colors.len()) {
            let a = mesh.triangle_area(t);
            match areas.iter_mut().find(|e| e.0 == colors[t]) {
                Some(e) => e.1 += a,
                None => areas.push((colors[t], a)),
            }
        }
        for (c, a) in areas {
            let share = if total_area > 0.0 {
                a / total_area
            } else {
                0.0
            };
            add(c, total_volume * share, model_before * share, 0);
        }
    } else {
        for p in parts {
            let printed = printed_volume(p.volume, p.outer_area + p.cut_area, params);
            add(p.color, p.volume.abs(), printed, 1);
        }
    }
    per_color.sort_by_key(|u| u.color);
    let model_after: f64 = per_color.iter().map(|u| u.filament).sum();
    let after = PrintEstimate {
        filament_changes: 0,
        print_time: model_after / params.density * 1000.0 / flow,
        model_filament: model_after,
        waste_filament: 0.0,
        cost: model_after * params.price_per_kg / 1000.0,
    };
    SavingsEstimate {
        layers: profile.layers.len(),
        multicolor_layers: multi,
        plates: per_color.len(),
        saved_time: before.print_time - after.print_time,
        saved_filament: before.total_filament() - after.total_filament(),
        saved_cost: before.cost - after.cost,
        saved_changes: changes,
        before,
        after,
        per_color,
    }
}

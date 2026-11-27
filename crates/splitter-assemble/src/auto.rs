//! Assembly by position: every part is put back where its `splitter:origin` record says.

use crate::check::{analyze_fit, FitReport, Tolerance, Warning};
use crate::math::Transform;
use crate::part::Part;
use std::collections::BTreeMap;

/// Result of [`assemble_by_origin`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OriginAssembly {
    /// Placement per part (part coordinates -> original model frame); `None` = not placed.
    pub transforms: Vec<Option<Transform>>,
    /// Tolerance check of the placed parts.
    pub fit: FitReport,
    /// Metadata warnings followed by the warnings of the tolerance check.
    pub warnings: Vec<Warning>,
}

impl OriginAssembly {
    pub fn unplaced(&self) -> Vec<usize> {
        (0..self.transforms.len())
            .filter(|&i| self.transforms[i].is_none())
            .collect()
    }
}

/// Places all parts that carry an origin transform and checks the result against `tol`.
/// Parts without metadata stay unplaced (hand them to
/// [`propose_arrangement`](crate::matching::propose_arrangement) with the placements as `fixed`).
pub fn assemble_by_origin(parts: &[Part], tol: &Tolerance) -> OriginAssembly {
    let mut warnings = Vec::new();
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, p) in parts.iter().enumerate() {
        if p.original_transform.is_some() {
            groups
                .entry(p.source_object.as_deref().unwrap_or(""))
                .or_default()
                .push(i);
        } else {
            warnings.push(Warning::MissingOrigin { part: i });
        }
    }
    if groups.len() > 1 {
        warnings.push(Warning::MixedModels {
            models: groups.keys().map(|k| k.to_string()).collect(),
        });
    }
    let mut transforms = vec![None; parts.len()];
    // Largest group wins (first one on ties).
    let main = groups
        .iter()
        .max_by(|a, b| a.1.len().cmp(&b.1.len()).then(b.0.cmp(a.0)))
        .map(|(k, v)| (*k, v.clone()));
    if let Some((model, members)) = main {
        let mut seen: BTreeMap<u32, usize> = BTreeMap::new();
        let mut seen_ids: BTreeMap<&str, usize> = BTreeMap::new();
        let count = members
            .iter()
            .filter_map(|&i| parts[i].piece.map(|(_, count)| count))
            .max()
            .unwrap_or(0);
        for &i in &members {
            let t = parts[i]
                .original_transform
                .expect("grouped parts have a transform");
            if let Some(id) = parts[i].part_id.as_deref() {
                if let Some(&other) = seen_ids.get(id) {
                    warnings.push(Warning::DuplicatePiece { part: i, other });
                    continue;
                }
            }
            if let Some((index, _)) = parts[i].piece {
                if let Some(&other) = seen.get(&index) {
                    warnings.push(Warning::DuplicatePiece { part: i, other });
                    continue;
                }
                seen.insert(index, i);
            }
            if let Some(id) = parts[i].part_id.as_deref() {
                seen_ids.insert(id, i);
            }
            if t.mirrors() {
                warnings.push(Warning::Mirrored { part: i });
            }
            let err = t.orthonormal_error();
            if err > 1e-6 {
                warnings.push(Warning::NonRigid {
                    part: i,
                    error: err,
                });
            }
            transforms[i] = Some(t);
        }
        let missing: Vec<u32> = (0..count).filter(|k| !seen.contains_key(k)).collect();
        if !missing.is_empty() {
            warnings.push(Warning::MissingPieces {
                model: model.to_string(),
                missing,
            });
        }
    }
    for (i, t) in transforms.iter().enumerate() {
        if t.is_none() && parts[i].original_transform.is_some() {
            warnings.push(Warning::Unplaced { part: i });
        }
    }
    let fit = analyze_fit(parts, &transforms, tol);
    warnings.extend(fit.warnings.iter().cloned());
    OriginAssembly {
        transforms,
        fit,
        warnings,
    }
}

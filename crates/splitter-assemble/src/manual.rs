//! Manual assembly: "lay face A of part 1 onto face B of part 2", rotate / slide about the face
//! normal, snap, undo. The session only produces transforms; the viewer owns the interaction.

use crate::build::{build, Assembled, BuildOptions};
use crate::check::{analyze_fit, FitReport, Tolerance};
use crate::faces::{extract_planar_faces, face_at_triangle, FaceOptions, PlanarFace};
use crate::matching::FaceRef;
use crate::math::Transform;
use crate::part::Part;
use crate::register::{mate_transform, register_near, FaceFit, RegisterOptions};
use std::fmt;

/// Snapping behaviour of a mate.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Snap {
    /// Use rotation and offset exactly as given.
    #[default]
    None,
    /// Round the rotation to a multiple of this many degrees.
    Angle(f64),
    /// Register the outlines: take the fitting rotation closest to the given one and centre the
    /// outlines on each other. Falls back to `None` if the outlines do not fit.
    Contour,
}

/// "Lay face `moving` onto face `fixed`".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MateRequest {
    pub moving: FaceRef,
    pub fixed: FaceRef,
    /// Rotation about the face normal, degrees.
    pub rotation_deg: f64,
    /// Shift inside the face plane (axes of the fixed face, see `PlanarFace::basis`), mm.
    pub offset: [f64; 2],
    /// Distance between the faces, mm (0 = touching).
    pub gap: f64,
    pub snap: Snap,
}

impl MateRequest {
    pub fn new(moving: FaceRef, fixed: FaceRef) -> Self {
        Self {
            moving,
            fixed,
            rotation_deg: 0.0,
            offset: [0.0; 2],
            gap: 0.0,
            snap: Snap::Contour,
        }
    }
}

/// Outcome of a mate or of an adjustment.
#[derive(Debug, Clone, PartialEq)]
pub struct MateResult {
    /// New placement of the moving part.
    pub transform: Transform,
    /// All parts that moved (the moving part and everything attached to it).
    pub moved: Vec<usize>,
    /// Effective rotation / offset after snapping.
    pub rotation_deg: f64,
    pub offset: [f64; 2],
    /// True if contour snapping found a fit (then `fit` holds its figures).
    pub snapped: bool,
    pub fit: Option<FaceFit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualError {
    UnknownPart,
    UnknownFace,
    SamePart,
    /// The fixed part is itself attached to the moving part.
    Cycle,
    /// The part has no mate to adjust.
    NotMated,
}

impl fmt::Display for ManualError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownPart => "unknown part",
            Self::UnknownFace => "unknown face",
            Self::SamePart => "both faces belong to the same part",
            Self::Cycle => "the fixed part is attached to the moving part",
            Self::NotMated => "the part has no mate",
        })
    }
}

impl std::error::Error for ManualError {}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Mate {
    moving_face: usize,
    fixed: FaceRef,
    rotation_deg: f64,
    offset: [f64; 2],
    gap: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct State {
    transforms: Vec<Transform>,
    mates: Vec<Option<Mate>>,
}

/// Interactive assembly session over a fixed set of parts.
pub struct ManualSession<'a> {
    parts: &'a [Part],
    face_opts: FaceOptions,
    register: RegisterOptions,
    /// Minimum fit quality for contour snapping.
    pub snap_min_quality: f64,
    faces: Vec<Vec<PlanarFace>>,
    state: State,
    undo: Vec<State>,
    redo: Vec<State>,
}

impl<'a> ManualSession<'a> {
    /// Starts with all parts where they are (identity placements).
    pub fn new(parts: &'a [Part], face_opts: FaceOptions) -> Self {
        let faces = parts
            .iter()
            .map(|p| extract_planar_faces(&p.mesh, &face_opts))
            .collect();
        let state = State {
            transforms: vec![Transform::IDENTITY; parts.len()],
            mates: vec![None; parts.len()],
        };
        Self {
            parts,
            face_opts,
            register: RegisterOptions {
                try_mirror: false,
                ..Default::default()
            },
            snap_min_quality: 0.5,
            faces,
            state,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// Starts from existing placements (for example a proposal); unplaced parts stay at identity.
    pub fn with_transforms(
        parts: &'a [Part],
        face_opts: FaceOptions,
        transforms: &[Option<Transform>],
    ) -> Self {
        let mut s = Self::new(parts, face_opts);
        for (i, t) in transforms.iter().enumerate().take(parts.len()) {
            if let Some(t) = t {
                s.state.transforms[i] = *t;
            }
        }
        s
    }

    /// Selectable planar faces of a part (part coordinates), largest first.
    pub fn faces(&self, part: usize) -> &[PlanarFace] {
        self.faces.get(part).map(|f| f.as_slice()).unwrap_or(&[])
    }

    /// Face under a picked triangle. Small faces that are not in the list yet are added to it.
    pub fn pick_face(&mut self, part: usize, triangle: usize) -> Option<FaceRef> {
        let list = self.faces.get(part)?;
        if let Some(face) = list
            .iter()
            .position(|f| f.triangles.contains(&(triangle as u32)))
        {
            return Some(FaceRef { part, face });
        }
        let f = face_at_triangle(&self.parts[part].mesh, triangle, &self.face_opts)?;
        self.faces[part].push(f);
        Some(FaceRef {
            part,
            face: self.faces[part].len() - 1,
        })
    }

    pub fn transform(&self, part: usize) -> Option<Transform> {
        self.state.transforms.get(part).copied()
    }

    /// Current placements of all parts.
    pub fn transforms(&self) -> Vec<Option<Transform>> {
        self.state.transforms.iter().map(|t| Some(*t)).collect()
    }

    fn face(&self, r: FaceRef) -> Result<&PlanarFace, ManualError> {
        self.faces
            .get(r.part)
            .ok_or(ManualError::UnknownPart)?
            .get(r.face)
            .ok_or(ManualError::UnknownFace)
    }

    /// Parts attached to `part` through mates (transitively), including `part`.
    fn attached(&self, part: usize) -> Vec<usize> {
        let mut out = vec![part];
        let mut head = 0;
        while head < out.len() {
            let p = out[head];
            head += 1;
            for (i, m) in self.state.mates.iter().enumerate() {
                if m.is_some_and(|m| m.fixed.part == p) && !out.contains(&i) {
                    out.push(i);
                }
            }
        }
        out
    }

    fn commit(&mut self, before: State) {
        if before != self.state {
            self.undo.push(before);
            self.redo.clear();
        }
    }

    /// Re-evaluates the mate of `part` and moves it and everything attached to it.
    fn apply_mate(&mut self, part: usize) -> Result<Vec<usize>, ManualError> {
        let m = self.state.mates[part].ok_or(ManualError::NotMated)?;
        let fa = self.face(m.fixed)?;
        let fb = self.face(FaceRef {
            part,
            face: m.moving_face,
        })?;
        let local = mate_transform(fa, fb, m.rotation_deg.to_radians(), m.offset, m.gap, false);
        let target = self.state.transforms[m.fixed.part].after(&local);
        let delta = target.after(
            &self.state.transforms[part]
                .inverse()
                .unwrap_or(Transform::IDENTITY),
        );
        let moved = self.attached(part);
        for &i in &moved {
            self.state.transforms[i] = if i == part {
                target
            } else {
                delta.after(&self.state.transforms[i])
            };
        }
        Ok(moved)
    }

    fn result(
        &self,
        part: usize,
        moved: Vec<usize>,
        snapped: bool,
        fit: Option<FaceFit>,
    ) -> MateResult {
        let m = self.state.mates[part].expect("mated");
        MateResult {
            transform: self.state.transforms[part],
            moved,
            rotation_deg: m.rotation_deg,
            offset: m.offset,
            snapped,
            fit,
        }
    }

    /// Lays the moving face onto the fixed face. Parts attached to the moving part follow.
    pub fn mate(&mut self, req: &MateRequest) -> Result<MateResult, ManualError> {
        if req.moving.part == req.fixed.part {
            return Err(ManualError::SamePart);
        }
        let fa = self.face(req.fixed)?.clone();
        let fb = self.face(req.moving)?.clone();
        if self.attached(req.moving.part).contains(&req.fixed.part) {
            return Err(ManualError::Cycle);
        }
        let before = self.state.clone();
        let mut mate = Mate {
            moving_face: req.moving.face,
            fixed: req.fixed,
            rotation_deg: req.rotation_deg,
            offset: req.offset,
            gap: req.gap,
        };
        let (mut snapped, mut fit) = (false, None);
        match req.snap {
            Snap::None => {}
            Snap::Angle(step) if step > 0.0 => {
                mate.rotation_deg = (req.rotation_deg / step).round() * step
            }
            Snap::Angle(_) => {}
            Snap::Contour => {
                if let Some(f) =
                    register_near(&fa, &fb, &self.register, req.rotation_deg.to_radians())
                {
                    if f.quality >= self.snap_min_quality {
                        mate.rotation_deg = f.angle.to_degrees();
                        mate.offset = f.shift;
                        snapped = true;
                    }
                    fit = Some(f);
                }
            }
        }
        self.state.mates[req.moving.part] = Some(mate);
        let moved = self.apply_mate(req.moving.part)?;
        self.commit(before);
        Ok(self.result(req.moving.part, moved, snapped, fit))
    }

    fn adjust(
        &mut self,
        part: usize,
        f: impl FnOnce(&mut Mate),
    ) -> Result<MateResult, ManualError> {
        let before = self.state.clone();
        let m = self
            .state
            .mates
            .get_mut(part)
            .ok_or(ManualError::UnknownPart)?
            .as_mut()
            .ok_or(ManualError::NotMated)?;
        f(m);
        let moved = self.apply_mate(part)?;
        self.commit(before);
        Ok(self.result(part, moved, false, None))
    }

    /// Turns a mated part about the normal of its mate face (through the face centroid plus offset).
    pub fn rotate(&mut self, part: usize, delta_deg: f64) -> Result<MateResult, ManualError> {
        self.adjust(part, |m| m.rotation_deg += delta_deg)
    }

    /// Shifts a mated part inside the mate plane.
    pub fn slide(&mut self, part: usize, delta: [f64; 2]) -> Result<MateResult, ManualError> {
        self.adjust(part, |m| {
            m.offset = [m.offset[0] + delta[0], m.offset[1] + delta[1]]
        })
    }

    /// Sets the distance between the mated faces.
    pub fn set_gap(&mut self, part: usize, gap: f64) -> Result<MateResult, ManualError> {
        self.adjust(part, |m| m.gap = gap)
    }

    /// Places a part freely (drops its mate); attached parts follow.
    pub fn set_transform(&mut self, part: usize, t: Transform) -> Result<Vec<usize>, ManualError> {
        if part >= self.parts.len() {
            return Err(ManualError::UnknownPart);
        }
        let before = self.state.clone();
        let delta = t.after(
            &self.state.transforms[part]
                .inverse()
                .unwrap_or(Transform::IDENTITY),
        );
        let moved = self.attached(part);
        for &i in &moved {
            self.state.transforms[i] = if i == part {
                t
            } else {
                delta.after(&self.state.transforms[i])
            };
        }
        self.state.mates[part] = None;
        self.commit(before);
        Ok(moved)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Reverts the last change. Returns false if there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(s) => {
                self.redo.push(std::mem::replace(&mut self.state, s));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(s) => {
                self.undo.push(std::mem::replace(&mut self.state, s));
                true
            }
            None => false,
        }
    }

    /// Gap / overlap check of the current placements.
    pub fn check(&self, tol: &Tolerance) -> FitReport {
        analyze_fit(self.parts, &self.transforms(), tol)
    }

    /// Assembled mesh of the current placements.
    pub fn build(&self, opts: &BuildOptions) -> Assembled {
        build(self.parts, &self.transforms(), opts)
    }
}

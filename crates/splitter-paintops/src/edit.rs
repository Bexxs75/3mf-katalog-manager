//! Undo protocol: every operation returns an [`Edit`], the list of changes
//! it made. [`Edit::revert`] takes them back and returns the edit that
//! redoes them.

use crate::hash::FastMap;
use splitter_mesh::Mesh;

/// Earlier content of one triangle slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriRecord {
    pub index: u32,
    pub triangle: [u32; 3],
    pub attr: u32,
}

/// The changes of one operation, enough to take it back.
///
/// Operations only overwrite existing triangles and append triangles and
/// vertices; an edit that came out of [`Edit::revert`] may also shrink the
/// mesh, which is why the removed tail is part of the record.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Edit {
    pub tris_before: u32,
    pub verts_before: u32,
    pub tris_after: u32,
    pub verts_after: u32,
    /// Content the changed triangles had before, ascending by index. Only
    /// triangles that exist before and after the edit.
    pub overwritten: Vec<TriRecord>,
    /// Triangles (with attribute) the edit cut off the end.
    pub removed_triangles: Vec<([u32; 3], u32)>,
    /// Vertices the edit cut off the end.
    pub removed_positions: Vec<[f64; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    /// The mesh is not in the state the edit left it in.
    MeshMismatch,
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "mesh does not match the state after the edit")
    }
}

impl std::error::Error for EditError {}

impl Edit {
    /// Nothing changed.
    pub fn is_empty(&self) -> bool {
        self.overwritten.is_empty()
            && self.tris_before == self.tris_after
            && self.verts_before == self.verts_after
    }

    /// Number of existing triangles the edit recoloured or replaced.
    pub fn changed_triangles(&self) -> usize {
        self.overwritten.len()
    }

    /// Takes the edit back. Returns the opposite edit (reverting that one
    /// redoes the operation).
    pub fn revert(&self, mesh: &mut Mesh) -> Result<Edit, EditError> {
        if mesh.triangles.len() != self.tris_after as usize
            || mesh.positions.len() != self.verts_after as usize
            || mesh.tri_attr.len() != mesh.triangles.len()
        {
            return Err(EditError::MeshMismatch);
        }
        let (tb, vb) = (self.tris_before as usize, self.verts_before as usize);
        let mut inverse = Edit {
            tris_before: self.tris_after,
            verts_before: self.verts_after,
            tris_after: self.tris_before,
            verts_after: self.verts_before,
            ..Default::default()
        };
        inverse.overwritten = self
            .overwritten
            .iter()
            .map(|r| TriRecord {
                index: r.index,
                triangle: mesh.triangles[r.index as usize],
                attr: mesh.tri_attr[r.index as usize],
            })
            .collect();
        if mesh.triangles.len() > tb {
            inverse.removed_triangles = (tb..mesh.triangles.len())
                .map(|i| (mesh.triangles[i], mesh.tri_attr[i]))
                .collect();
            mesh.triangles.truncate(tb);
            mesh.tri_attr.truncate(tb);
        }
        if mesh.positions.len() > vb {
            inverse.removed_positions = mesh.positions.split_off(vb);
        }
        mesh.positions.extend_from_slice(&self.removed_positions);
        for (tri, attr) in &self.removed_triangles {
            mesh.triangles.push(*tri);
            mesh.tri_attr.push(*attr);
        }
        for r in &self.overwritten {
            mesh.triangles[r.index as usize] = r.triangle;
            mesh.tri_attr[r.index as usize] = r.attr;
        }
        Ok(inverse)
    }
}

/// Undo/redo stack of edits.
#[derive(Debug, Clone, Default)]
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records an operation. Empty edits are ignored.
    pub fn push(&mut self, edit: Edit) {
        if !edit.is_empty() {
            self.undo.push(edit);
            self.redo.clear();
        }
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// Takes the last operation back. `Ok(false)` when there is none.
    pub fn undo(&mut self, mesh: &mut Mesh) -> Result<bool, EditError> {
        let Some(edit) = self.undo.last() else {
            return Ok(false);
        };
        let inverse = edit.revert(mesh)?;
        self.undo.pop();
        self.redo.push(inverse);
        Ok(true)
    }

    /// Redoes the operation taken back last. `Ok(false)` when there is none.
    pub fn redo(&mut self, mesh: &mut Mesh) -> Result<bool, EditError> {
        let Some(edit) = self.redo.last() else {
            return Ok(false);
        };
        let inverse = edit.revert(mesh)?;
        self.redo.pop();
        self.undo.push(inverse);
        Ok(true)
    }
}

/// Collects the changes of one operation while it runs.
pub(crate) struct Recorder<'a> {
    pub mesh: &'a mut Mesh,
    tris0: usize,
    verts0: usize,
    saved: FastMap<u32, ([u32; 3], u32)>,
}

impl<'a> Recorder<'a> {
    /// Starts recording. A mesh without attributes gets attribute 0 for
    /// every triangle first (not part of the edit, it changes no colour).
    pub fn new(mesh: &'a mut Mesh) -> Self {
        if mesh.tri_attr.len() != mesh.triangles.len() {
            mesh.tri_attr.resize(mesh.triangles.len(), 0);
        }
        let (tris0, verts0) = (mesh.triangles.len(), mesh.positions.len());
        Self {
            mesh,
            tris0,
            verts0,
            saved: FastMap::default(),
        }
    }

    fn save(&mut self, i: usize) {
        if i < self.tris0 {
            let (tri, attr) = (self.mesh.triangles[i], self.mesh.tri_attr[i]);
            self.saved.entry(i as u32).or_insert((tri, attr));
        }
    }

    pub fn set_attr(&mut self, i: usize, attr: u32) {
        if self.mesh.tri_attr[i] != attr {
            self.save(i);
            self.mesh.tri_attr[i] = attr;
        }
    }

    pub fn replace(&mut self, i: usize, tri: [u32; 3]) {
        self.save(i);
        self.mesh.triangles[i] = tri;
    }

    pub fn push_tri(&mut self, tri: [u32; 3], attr: u32) -> u32 {
        self.mesh.triangles.push(tri);
        self.mesh.tri_attr.push(attr);
        (self.mesh.triangles.len() - 1) as u32
    }

    pub fn push_vertex(&mut self, p: [f64; 3]) -> u32 {
        self.mesh.positions.push(p);
        (self.mesh.positions.len() - 1) as u32
    }

    pub fn finish(self) -> Edit {
        let mesh = self.mesh;
        let mut overwritten: Vec<TriRecord> = self
            .saved
            .into_iter()
            .filter(|(i, (tri, attr))| {
                mesh.triangles[*i as usize] != *tri || mesh.tri_attr[*i as usize] != *attr
            })
            .map(|(index, (triangle, attr))| TriRecord {
                index,
                triangle,
                attr,
            })
            .collect();
        overwritten.sort_unstable_by_key(|r| r.index);
        Edit {
            tris_before: self.tris0 as u32,
            verts_before: self.verts0 as u32,
            tris_after: mesh.triangles.len() as u32,
            verts_after: mesh.positions.len() as u32,
            overwritten,
            removed_triangles: Vec::new(),
            removed_positions: Vec::new(),
        }
    }
}

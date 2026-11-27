//! A mesh with its neighbourhood and undo history: the convenient way to
//! run several operations in a row.

use crate::edit::{EditError, History};
use crate::paint::{self, Brush, FillOptions, HeightBand};
use crate::smooth::{smooth_boundaries, SmoothError, SmoothOptions, SmoothReport};
use crate::topo::Topology;
use splitter_mesh::Mesh;

pub struct Session {
    mesh: Mesh,
    topo: Option<Topology>,
    history: History,
}

impl Session {
    pub fn new(mut mesh: Mesh) -> Self {
        if mesh.tri_attr.len() != mesh.triangles.len() {
            mesh.tri_attr.resize(mesh.triangles.len(), 0);
        }
        Self {
            mesh,
            topo: None,
            history: History::new(),
        }
    }

    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    pub fn into_mesh(self) -> Mesh {
        self.mesh
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// Neighbourhood of the current mesh (built when first needed).
    pub fn topology(&mut self) -> &Topology {
        let mesh = &self.mesh;
        self.topo.get_or_insert_with(|| Topology::build(mesh))
    }

    fn done(&mut self, edit: crate::edit::Edit) -> usize {
        if edit.tris_before != edit.tris_after {
            self.topo = None;
        }
        let changed = edit.changed_triangles() + (edit.tris_after - edit.tris_before) as usize;
        self.history.push(edit);
        changed
    }

    /// Fills the region around `seed`. Returns how many triangles changed.
    pub fn fill(&mut self, seed: u32, color: u32, opts: &FillOptions) -> usize {
        self.topology();
        let topo = self.topo.as_ref().expect("built above");
        let edit = paint::fill(&mut self.mesh, topo, seed, color, opts);
        self.done(edit)
    }

    pub fn brush(&mut self, brush: &Brush) -> usize {
        self.topology();
        let topo = self.topo.as_ref().expect("built above");
        let edit = paint::brush(&mut self.mesh, topo, brush);
        self.done(edit)
    }

    pub fn height_band(&mut self, band: &HeightBand) -> usize {
        let edit = paint::height_band(&mut self.mesh, band);
        self.done(edit)
    }

    pub fn smooth_boundaries(&mut self, opts: &SmoothOptions) -> Result<SmoothReport, SmoothError> {
        let (edit, report) = smooth_boundaries(&mut self.mesh, opts)?;
        self.done(edit);
        Ok(report)
    }

    pub fn undo(&mut self) -> Result<bool, EditError> {
        self.topo = None;
        self.history.undo(&mut self.mesh)
    }

    pub fn redo(&mut self) -> Result<bool, EditError> {
        self.topo = None;
        self.history.redo(&mut self.mesh)
    }
}

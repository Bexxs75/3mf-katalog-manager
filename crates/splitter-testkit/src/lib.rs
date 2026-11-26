//! Test kit for the splitter crates: deterministic reference models, deliberately broken
//! meshes, painted variants, large meshes, assertion helpers and proptest strategies.
//!
//! ```
//! use splitter_testkit::{models, check};
//! let m = models::icosphere(10.0, 2);
//! check::assert_watertight(&m);
//! ```

#![forbid(unsafe_code)]

pub mod broken;
pub mod check;
pub mod models;
pub mod painted;
pub mod strategies;

/// Large meshes for performance tests.
pub mod large {
    pub use crate::painted::{large_icosphere, large_torus_1m, large_torus_1m_painted};
}

pub use check::{
    assert_attr_areas_close, assert_attr_counts, assert_clean, assert_no_degenerate,
    assert_same_surface_area, assert_volume_close, assert_watertight, attr_areas, attr_counts,
};

#[cfg(test)]
mod tests {
    use super::*;
    use splitter_mesh::{analyze, Topology};

    fn genus0_clean(m: &splitter_mesh::Mesh) {
        let r = assert_clean(m);
        assert_eq!(r.euler_characteristic, 2, "{r:?}");
        assert_eq!(r.components, 1);
    }

    #[test]
    fn reference_models_are_clean() {
        genus0_clean(&models::cube(10.0));
        genus0_clean(&models::cuboid_grid([3.0, 4.0, 5.0], 5));
        genus0_clean(&models::icosphere(5.0, 3));
        genus0_clean(&models::cylinder(4.0, 9.0, 24));
        genus0_clean(&models::pyramid(10.0, 7.0));
        genus0_clean(&models::l_shape());
        genus0_clean(&models::t_shape());
        genus0_clean(&models::coplanar_faces());
        let t = assert_clean(&models::torus(20.0, 5.0, 24, 12));
        assert_eq!(t.genus(), Some(1));
    }

    #[test]
    fn reference_volumes() {
        assert_volume_close(&models::cube(10.0), 1000.0, 1e-12);
        assert_volume_close(&models::cuboid_grid([3.0, 4.0, 5.0], 5), 60.0, 1e-12);
        assert_volume_close(&models::l_shape(), 5000.0, 1e-12);
        assert_volume_close(&models::t_shape(), 5000.0, 1e-12);
        assert_volume_close(&models::pyramid(10.0, 6.0), 200.0, 1e-12);
        assert_volume_close(
            &models::cylinder(4.0, 9.0, 24),
            models::cylinder_volume(4.0, 9.0, 24),
            1e-12,
        );
        assert_volume_close(
            &models::icosphere(10.0, 5),
            models::sphere_volume(10.0),
            2e-3,
        );
        assert_volume_close(
            &models::torus(20.0, 5.0, 200, 100),
            models::torus_volume(20.0, 5.0),
            2e-3,
        );
        assert_volume_close(&models::hollow_cube(10.0, 1.0), 1000.0 - 512.0, 1e-12);
        assert_eq!(models::icosphere(1.0, 2).triangles.len(), 320);
    }

    #[test]
    fn hollow_and_multi_body() {
        let r = assert_watertight(&models::hollow_cube(10.0, 1.0));
        assert_eq!((r.components, r.closed_components), (2, 2));
        let r = assert_watertight(&models::hollow_sphere(10.0, 8.0, 2));
        assert_eq!(r.components, 2);
        let r = assert_watertight(&models::two_bodies());
        assert_eq!(r.components, 2);
        assert_volume_close(&models::two_bodies(), 2000.0, 1e-12);
    }

    #[test]
    fn broken_models_trigger_their_counters() {
        let r = analyze(&broken::with_hole());
        assert_eq!((r.holes, r.boundary_edges, r.open_components), (1, 4, 1));
        let r = analyze(&broken::with_holes(3));
        assert_eq!((r.holes, r.boundary_edges), (3, 12));
        let r = analyze(&broken::with_flipped_faces());
        assert_eq!(r.flipped_triangles, 2);
        assert!(r.inconsistent_edges > 0);
        let r = analyze(&broken::inverted_cube());
        assert!(r.is_watertight() && r.flipped_triangles == 12 && r.volume < 0.0);
        let r = analyze(&broken::non_manifold_edge());
        assert_eq!(r.non_manifold_edges, 1);
        assert_eq!(r.singular_vertices, 2, "{r:?}");
        let r = analyze(&broken::with_fin());
        assert_eq!((r.non_manifold_edges, r.boundary_edges), (1, 2));
        let r = analyze(&broken::with_degenerate());
        assert_eq!(r.degenerate_triangles, 2);
        let r = analyze(&broken::with_duplicates());
        assert_eq!(r.duplicate_triangles, 2);
        let r = analyze(&broken::with_loose_parts());
        assert_eq!(
            (
                r.components,
                r.closed_components,
                r.open_components,
                r.unreferenced_vertices
            ),
            (3, 2, 1, 1)
        );
        let m = broken::touching_vertex();
        let r = analyze(&m);
        assert_eq!(
            (r.singular_vertices, r.non_manifold_edges, r.components),
            (1, 0, 2)
        );
        assert_eq!(Topology::build(&m).vertex_components().count, 1);
        let r = analyze(&broken::triangle_soup(&models::cube(1.0)));
        assert_eq!(r.boundary_edges, 36);
    }

    #[test]
    fn painted_models() {
        let h = painted::hemispheres(3);
        let c = attr_counts(&h);
        assert_eq!(c.keys().copied().collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(c.values().sum::<usize>(), 1280);
        let s = painted::stripes(3, 5, 0);
        assert_eq!(attr_counts(&s).len(), 5);
        let z = painted::zigzag(4, 6, 3.0);
        assert_eq!(attr_counts(&z).len(), 2);
        assert_attr_counts(
            &painted::cube_faces(),
            &[(1, 2), (2, 2), (3, 2), (4, 2), (5, 2), (6, 2)],
        );
        assert_attr_counts(&painted::single_island(), &[(0, 11), (1, 1)]);
        assert_watertight(&h);
    }

    #[test]
    fn deterministic_generators() {
        assert_eq!(models::icosphere(3.0, 3), models::icosphere(3.0, 3));
        assert_eq!(
            broken::jittered_soup(&models::cube(1.0), 1e-3, 7),
            broken::jittered_soup(&models::cube(1.0), 1e-3, 7)
        );
    }
}

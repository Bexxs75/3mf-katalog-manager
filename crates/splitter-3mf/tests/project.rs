//! Reading, round trip and writing of split parts, on projects in the layout of the slicers.

mod common;

use common::*;
use splitter_3mf::model::TriColumn;
use splitter_3mf::split::{OriginSource, SPLIT_INFO};
use splitter_3mf::verify::{check_consistency, compare, plate_position_mismatches, Level};
use splitter_3mf::{
    apply_split, read_part_origins, write_split, Document, Limits, PlateMode, SplitOptions,
    SplitPart, Structure, Thumbnails, Transform,
};

fn doc(bytes: &[u8]) -> Document {
    Document::read_with(bytes, &Limits::small()).unwrap()
}

#[test]
fn reads_bambu_project() {
    let d = doc(&bambu_project());
    assert_eq!(d.structure(), Structure::Bambu);
    assert_eq!(d.application().as_deref(), Some("BambuStudio-02.00.03.54"));
    assert_eq!(d.model_paths().count(), 3);
    let b = d.build_objects().unwrap();
    assert_eq!(b.len(), 2);
    assert_eq!(
        (
            b[0].object_id,
            b[0].name.as_deref(),
            b[0].plate,
            b[0].extruder
        ),
        (2, Some("Würfel & Co"), Some(1), Some(1))
    );
    assert_eq!(
        (
            b[1].object_id,
            b[1].name.as_deref(),
            b[1].plate,
            b[1].extruder
        ),
        (4, Some("Keil"), Some(2), Some(2))
    );
    assert_eq!(b[0].transform.apply([0., 0., 0.]), [128., 128., 10.]);
    let f = d.filaments();
    assert_eq!(
        (f.len(), f[2].colour.as_deref(), f[2].material.as_deref()),
        (3, Some("#F72323"), Some("PETG"))
    );
    let s = d.model_settings().unwrap().unwrap();
    assert_eq!(
        (
            s.plates.len(),
            s.plates[0].name.as_str(),
            s.plates[1].locked
        ),
        (2, "Bunt", true)
    );
    assert_eq!(s.assemble.len(), 2);
    let grid = d.plate_grid().unwrap();
    assert_eq!((grid.bed, grid.plate_count), ((256., 256.), 2));
    assert!(plate_position_mismatches(&d).is_empty());
    assert!(
        check_consistency(&d).is_empty(),
        "{:?}",
        check_consistency(&d)
    );

    let sliced = d.sliced_plates().unwrap();
    assert_eq!(
        (sliced.len(), sliced[0].index, sliced[0].prediction_s),
        (1, 1, Some(1234.0))
    );
    assert_eq!(
        (sliced[0].filaments[0].used_g, sliced[0].objects[0].0),
        (Some(3.5), Some(463))
    );
    assert_eq!(d.plate_thumbnail(1), Some(PNG));
    assert_eq!(d.plate_thumbnail(2), Some(PNG));
    assert_eq!(d.plate_thumbnail(3), None);

    let cube = d.resolve_object(2).unwrap();
    assert_eq!(cube.name.as_deref(), Some("Würfel & Co"));
    assert!((cube.mesh.signed_volume() - 8000.0).abs() < 1e-9);
    // Filament per triangle: paint where painted, the object's filament elsewhere; the
    // subdivided triangle gets its dominant colour.
    assert_eq!(cube.mesh.tri_attr, vec![1, 1, 2, 2, 3, 1, 1, 1, 1, 1, 1, 1]);
    assert!(cube.paint_subdivided);
    assert_eq!(cube.columns.len(), 2);
    assert_eq!(cube.columns[0].get(5), Some("84443"));
    assert_eq!(cube.columns[1].name, "paint_supports");
    assert_eq!(cube.parts.len(), 1);
    assert_eq!(cube.parts[0].model_path, "3D/Objects/object_1.model");
    let wedge = d.resolve_object(4).unwrap();
    assert_eq!(wedge.mesh.tri_attr, vec![2; 12]);
    assert!(!wedge.paint_subdivided);
}

#[test]
fn untouched_write_keeps_every_byte_of_every_entry() {
    let bytes = bambu_project();
    let d = doc(&bytes);
    let again = doc(&d.write().unwrap());
    assert!(compare(&d, &again, Level::Bytes).is_empty());
    assert_eq!(d.package, again.package);
}

#[test]
fn regenerated_write_keeps_all_content() {
    for bytes in [bambu_project(), prusa_project()] {
        let d = doc(&bytes);
        let again = doc(&d.write_reserialized().unwrap());
        assert_eq!(compare(&d, &again, Level::Content), Vec::<String>::new());
        for b in d.build_objects().unwrap() {
            assert_eq!(
                d.resolve_object(b.object_id).unwrap(),
                again.resolve_object(b.object_id).unwrap()
            );
        }
        // And the regenerated file is stable: writing it again changes nothing.
        let third = doc(&again.write_reserialized().unwrap());
        assert!(compare(&again, &third, Level::Bytes).is_empty());
    }
}

fn cube_parts(d: &Document) -> Vec<SplitPart> {
    let cube = d.resolve_object(2).unwrap();
    let (a, b) = halves(&cube.mesh, 4);
    let col = |range: std::ops::Range<usize>| -> Vec<TriColumn> {
        cube.columns
            .iter()
            .map(|c| TriColumn::from_values(&c.name, range.clone().map(|i| c.get(i))))
            .collect()
    };
    vec![
        SplitPart {
            columns: col(0..4),
            ..SplitPart::new(2, a)
        },
        SplitPart {
            columns: col(4..12),
            ..SplitPart::new(2, b)
        },
    ]
}

#[test]
fn parts_drop_the_cover_of_the_whole_model_on_request() {
    use splitter_3mf::opc;
    let mut d = doc(&bambu_project());
    let cover = "Auxiliaries/.thumbnails/thumbnail_3mf.png";
    d.package.set(cover, PNG.to_vec());
    d.package
        .set("Auxiliaries/.thumbnails/thumbnail_small.png", PNG.to_vec());
    let limits = Limits::small();
    opc::add_relationship(
        &mut d.package,
        opc::ROOT_RELS,
        cover,
        opc::REL_THUMBNAIL,
        &limits,
    );
    let bytes = d.write().unwrap();
    let d = doc(&bytes);
    let parts = cube_parts(&d);
    let has_cover_rel = |r: &Document| {
        opc::relationships(&r.package, opc::ROOT_RELS, &limits)
            .iter()
            .any(|rel| rel.target.to_ascii_lowercase().contains(".thumbnails/"))
    };
    // A file that still shows the whole model keeps the cover (the default).
    let (out, _) = write_split(&d, &parts, &SplitOptions::default()).unwrap();
    let kept = doc(&out);
    assert!(kept.package.contains(cover) && has_cover_rel(&kept));
    // Parts get no cover: the catalog renders a picture of each part instead.
    let options = SplitOptions {
        keep_cover: false,
        ..SplitOptions::default()
    };
    let (out, report) = write_split(&d, &parts, &options).unwrap();
    let r = doc(&out);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    assert!(!r.package.contains(cover), "{:?}", report.removed_entries);
    assert!(!r.package.contains("Auxiliaries/.thumbnails/thumbnail_small.png"));
    assert!(!has_cover_rel(&r));
    // Other pictures of the model description stay.
    assert!(r.package.contains("Auxiliaries/Model Pictures/foto.webp"));
}

#[test]
fn split_in_place_keeps_project_consistent() {
    let bytes = bambu_project();
    let d = doc(&bytes);
    let parts = cube_parts(&d);
    let (out, report) = write_split(&d, &parts, &SplitOptions::default()).unwrap();
    let r = doc(&out);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    assert!(plate_position_mismatches(&r).is_empty());
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(report.plate_count, 2);

    let b = r.build_objects().unwrap();
    assert_eq!(b.len(), 3);
    let names: Vec<_> = b.iter().map(|x| x.name.clone().unwrap()).collect();
    assert_eq!(
        names,
        vec!["Keil", "Würfel & Co – Teil 1", "Würfel & Co – Teil 2"]
    );
    assert_eq!(
        b.iter().map(|x| x.plate).collect::<Vec<_>>(),
        vec![Some(2), Some(1), Some(1)]
    );
    assert_eq!(b[1].extruder, Some(1));
    // Same place as the original, same geometry, same paint.
    let original = d.resolve_object(2).unwrap();
    let mut got = Vec::new();
    for (i, x) in b[1..].iter().enumerate() {
        assert_eq!(x.transform, Transform::translation([128., 128., 10.]));
        let part = r.resolve_object(x.object_id).unwrap();
        assert_eq!(part.mesh.positions, parts[i].mesh.positions);
        assert_eq!(part.mesh.triangles, parts[i].mesh.triangles);
        // A column without any value is not written.
        assert_eq!(
            part.columns,
            parts[i]
                .columns
                .iter()
                .filter(|c| c.count() > 0)
                .cloned()
                .collect::<Vec<_>>()
        );
        got.extend(world_triangles(&part.mesh, &x.transform));
    }
    got.sort_unstable();
    assert_eq!(
        got,
        world_triangles(&original.mesh, &Transform::translation([128., 128., 10.]))
    );

    // The untouched object and everything the crate does not understand are unchanged.
    for name in [
        "3D/Objects/object_2.model",
        "Metadata/project_settings.config",
        "Auxiliaries/Model Pictures/foto.webp",
        "Metadata/zukunft_unbekannt.bin",
    ] {
        assert_eq!(r.package.get(name), d.package.get(name), "{name}");
    }
    // Stale data is gone, and nothing refers to it.
    for name in [
        "3D/Objects/object_1.model",
        "Metadata/plate_1.png",
        "Metadata/plate_2_small.png",
        "Metadata/top_1.png",
        "Metadata/plate_1.gcode",
        "Metadata/plate_1.gcode.md5",
        "Metadata/plate_1.json",
        "Metadata/cut_information.xml",
    ] {
        assert!(!r.package.contains(name), "{name} must be removed");
        assert!(
            report.removed_entries.iter().any(|e| e == name),
            "{name} must be reported"
        );
    }
    let rels = String::from_utf8(r.package.get("_rels/.rels").unwrap().to_vec()).unwrap();
    assert!(!rels.contains("png") && rels.contains("3dmodel.model"));
    let model_rels = String::from_utf8(
        r.package
            .get("3D/_rels/3dmodel.model.rels")
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(
        !model_rels.contains("object_1.model")
            && model_rels.contains("object_2.model")
            && model_rels.matches("teil_").count() == 2
    );
    let slice = String::from_utf8(
        r.package
            .get("Metadata/slice_info.config")
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(slice.contains("X-BBL-Client-Version") && !slice.contains("<plate>"));

    let s = r.model_settings().unwrap().unwrap();
    assert_eq!(s.plates.len(), 2);
    assert_eq!(
        (s.plates[0].name.as_str(), s.plates[0].instances.len()),
        ("Bunt", 2)
    );
    assert!(
        s.plates[0]
            .metadata
            .iter()
            .any(|(k, v)| k == "bed_type" && v == "textured_plate"),
        "plate settings survive"
    );
    assert!(!s
        .plates
        .iter()
        .any(|p| p.metadata.iter().any(|(k, _)| k.ends_with("_file"))));
    let part_cfg = s.object(b[1].object_id).unwrap();
    assert!(
        part_cfg
            .metadata
            .iter()
            .any(|(k, v)| k == "layer_height" && v == "0.12"),
        "object settings of the original carry over"
    );
    assert_eq!(part_cfg.parts.len(), 1);
    assert!(s.object(2).is_none());
    assert_eq!(s.assemble.len(), 3);
}

#[test]
fn one_plate_per_colour_with_single_coloured_parts() {
    let d = doc(&bambu_project());
    let cube = d.resolve_object(2).unwrap();
    // Three parts by filament.
    let parts: Vec<SplitPart> = [1u32, 2, 3]
        .iter()
        .map(|&f| {
            let tris: Vec<[u32; 3]> = cube
                .mesh
                .triangles
                .iter()
                .zip(&cube.mesh.tri_attr)
                .filter(|(_, a)| **a == f)
                .map(|(t, _)| *t)
                .collect();
            let mut m = splitter_mesh::Mesh::new(cube.mesh.positions.clone(), tris);
            m.tri_attr = vec![f; m.triangles.len()];
            SplitPart::new(2, m)
        })
        .collect();
    let (out, report) = write_split(&d, &parts, &SplitOptions::plate_per_colour()).unwrap();
    let r = doc(&out);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    assert_eq!(plate_position_mismatches(&r), vec![]);
    // The plate of the untouched object stays (now number 1); one new plate per filament follows.
    assert_eq!(report.plate_count, 4);
    let b = r.build_objects().unwrap();
    assert_eq!(
        b.iter()
            .map(|x| (x.name.clone().unwrap(), x.plate, x.extruder))
            .collect::<Vec<_>>(),
        vec![
            ("Keil".to_owned(), Some(1), Some(2)),
            ("Würfel & Co – Teil 1".to_owned(), Some(2), Some(1)),
            ("Würfel & Co – Teil 2".to_owned(), Some(3), Some(2)),
            ("Würfel & Co – Teil 3".to_owned(), Some(4), Some(3)),
        ]
    );
    let grid = r.plate_grid().unwrap();
    for x in &b[1..] {
        let part = r.resolve_object(x.object_id).unwrap();
        assert!(
            part.columns.iter().all(|c| c.name != "paint_color"),
            "single-coloured parts carry no colour paint"
        );
        assert_eq!(
            part.mesh.tri_attr,
            vec![x.extruder.unwrap(); part.mesh.triangles.len()]
        );
        let (lo, hi) = part.mesh.bounding_box().unwrap();
        let (wlo, whi) = (x.transform.apply(lo), x.transform.apply(hi));
        assert!(wlo[2].abs() < 1e-9, "parts sit on the bed");
        let o = grid.origin(x.plate.unwrap());
        assert!(
            wlo[0] >= o[0] && whi[0] <= o[0] + 256. && wlo[1] >= o[1] && whi[1] <= o[1] + 256.,
            "part lies on its plate"
        );
    }
    // Original positions are recorded twice: in the splitter's entry and in the assembly view.
    let (source, origins) = read_part_origins(&r).unwrap().unwrap();
    assert_eq!(source, OriginSource::SplitInfo);
    assert_eq!(origins.len(), 3);
    let mut assembled = Vec::new();
    for o in &origins {
        assert_eq!(
            (o.source_object, o.source_name.as_deref(), o.part_count),
            (Some(2), Some("Würfel & Co"), Some(3))
        );
        assembled.extend(world_triangles(
            &r.resolve_object(o.object_id).unwrap().mesh,
            &o.origin_transform,
        ));
    }
    assembled.sort_unstable();
    assert_eq!(
        assembled,
        world_triangles(&cube.mesh, &Transform::translation([128., 128., 10.])),
        "putting the parts back gives the original"
    );
    let mut without = r.clone();
    without.package.remove(SPLIT_INFO);
    let (source, fallback) = read_part_origins(&without).unwrap().unwrap();
    assert_eq!(source, OriginSource::AssemblyView);
    for o in &origins {
        assert!(fallback
            .iter()
            .any(|f| f.object_id == o.object_id && f.origin_transform == o.origin_transform));
    }
}

#[test]
fn tri_attr_becomes_paint_when_parts_stay_multicoloured() {
    let d = doc(&bambu_project());
    let cube = d.resolve_object(2).unwrap();
    let (a, b) = halves(&cube.mesh, 6);
    let parts = vec![
        SplitPart::new(2, a),
        SplitPart {
            filament: Some(3),
            ..SplitPart::new(2, b)
        },
    ];
    let (out, _) = write_split(&d, &parts, &SplitOptions::default()).unwrap();
    let r = doc(&out);
    let b = r.build_objects().unwrap();
    let first = r.resolve_object(b[1].object_id).unwrap();
    assert_eq!(first.mesh.tri_attr, vec![1, 1, 2, 2, 3, 1]);
    assert_eq!(
        first.columns[0].iter().collect::<Vec<_>>(),
        vec![None, None, Some("8"), Some("8"), Some("0C"), None]
    );
    let second = r.resolve_object(b[2].object_id).unwrap();
    assert_eq!(b[2].extruder, Some(3));
    assert_eq!(
        second.mesh.tri_attr,
        vec![1; 6],
        "triangles of filament 1 are painted on a part of filament 3"
    );
}

#[test]
fn explicit_plate_per_part_and_thumbnails() {
    let d = doc(&bambu_project());
    let mut parts = cube_parts(&d);
    parts[1].plate = Some(3);
    parts[1].name = Some("Deckel <oben>".into());
    let opts = SplitOptions {
        thumbnails: Thumbnails::Replace(vec![(1, PNG.to_vec()), (3, PNG.to_vec())]),
        ..SplitOptions::default()
    };
    let (r, report) = apply_split(d.clone(), &parts, &opts).unwrap();
    let r = doc(&r.write().unwrap());
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    assert!(plate_position_mismatches(&r).is_empty());
    assert_eq!(report.plate_count, 3);
    let b = r.build_objects().unwrap();
    assert_eq!(b[2].name.as_deref(), Some("Deckel <oben>"));
    assert_eq!(
        b.iter().map(|x| x.plate).collect::<Vec<_>>(),
        vec![Some(2), Some(1), Some(3)]
    );
    assert_eq!(
        b[1].transform,
        Transform::translation([128., 128., 10.]),
        "the part that stays keeps its exact place"
    );
    // Three plates still use two columns, so the untouched plate 2 does not move.
    assert_eq!(b[0].transform, Transform::translation([435.2, 128., 0.]));
    assert_eq!(r.package.get("Metadata/plate_3.png"), Some(PNG));
    let s = r.model_settings().unwrap().unwrap();
    assert!(s.plates[2]
        .metadata
        .iter()
        .any(|(k, v)| k == "thumbnail_file" && v == "Metadata/plate_3.png"));
    assert!(!s.plates[1]
        .metadata
        .iter()
        .any(|(k, _)| k == "thumbnail_file"));
    let bad = SplitOptions {
        thumbnails: Thumbnails::Replace(vec![(1, b"GIF89a".to_vec())]),
        ..SplitOptions::default()
    };
    assert!(write_split(&d, &parts, &bad).is_err());
}

#[test]
fn kept_objects_move_with_their_plate_when_the_grid_changes() {
    // Five plates need three columns instead of two; plate 2 keeps its origin, but with
    // PerPart on 6 parts the untouched object's plate becomes number 1.
    let d = doc(&bambu_project());
    let cube = d.resolve_object(2).unwrap();
    let parts: Vec<SplitPart> = (0..6)
        .map(|i| {
            SplitPart::new(
                2,
                splitter_mesh::Mesh::new(
                    cube.mesh.positions.clone(),
                    cube.mesh.triangles[i * 2..i * 2 + 2].to_vec(),
                ),
            )
        })
        .collect();
    let opts = SplitOptions {
        plate_mode: PlateMode::PerPart,
        ..SplitOptions::default()
    };
    let (out, report) = write_split(&d, &parts, &opts).unwrap();
    let r = doc(&out);
    assert_eq!(report.plate_count, 7);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    assert_eq!(plate_position_mismatches(&r), vec![]);
    let b = r.build_objects().unwrap();
    assert_eq!(b[0].plate, Some(1));
    assert_eq!(b[0].transform, Transform::translation([128., 128., 0.]));
}

#[test]
fn keep_source_and_several_sources() {
    let d = doc(&bambu_project());
    let wedge = d.resolve_object(4).unwrap();
    let mut parts = cube_parts(&d);
    let (a, b) = halves(&wedge.mesh, 6);
    parts.push(SplitPart::new(4, a));
    parts.push(SplitPart::new(4, b));
    let (out, _) = write_split(
        &d,
        &parts,
        &SplitOptions {
            keep_source: true,
            ..SplitOptions::default()
        },
    )
    .unwrap();
    let r = doc(&out);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    assert_eq!(r.build_objects().unwrap().len(), 6);
    assert!(r.package.contains("3D/Objects/object_1.model"));
    let (out, _) = write_split(&d, &parts, &SplitOptions::default()).unwrap();
    let r = doc(&out);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    let names: Vec<_> = r
        .build_objects()
        .unwrap()
        .into_iter()
        .map(|b| b.name.unwrap())
        .collect();
    assert_eq!(
        names,
        vec![
            "Würfel & Co – Teil 1",
            "Würfel & Co – Teil 2",
            "Keil – Teil 1",
            "Keil – Teil 2"
        ]
    );
    assert!(!r.package.contains("3D/Objects/object_2.model"));
}

#[test]
fn reads_and_splits_prusa_project() {
    let d = doc(&prusa_project());
    assert_eq!(d.structure(), Structure::Prusa);
    let b = d.build_objects().unwrap();
    assert_eq!(
        (b.len(), b[0].name.as_deref(), b[0].extruder, b[0].plate),
        (1, Some("Quader"), Some(1), None)
    );
    assert_eq!(
        d.filaments()
            .iter()
            .map(|f| f.colour.clone().unwrap())
            .collect::<Vec<_>>(),
        vec!["#FF8000", "#DB5182"]
    );
    assert!(
        check_consistency(&d).is_empty(),
        "{:?}",
        check_consistency(&d)
    );
    let o = d.resolve_object(1).unwrap();
    assert_eq!(
        o.mesh.triangles.len(),
        12,
        "the modifier volume is no geometry"
    );
    assert_eq!(
        (o.skipped.len(), o.skipped[0].subtype.as_str()),
        (1, "ParameterModifier")
    );
    // The modifier keeps its shape (for a notice or a negative volume), it is just no geometry.
    assert!(!o.skipped[0].mesh.triangles.is_empty());
    assert!(!o.skipped[0].is_negative());
    assert_eq!(o.mesh.tri_attr, vec![2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]);
    assert!((o.mesh.signed_volume() - 1000.0).abs() < 1e-9);

    let (a, c) = halves(&o.mesh, 6);
    let parts = vec![
        SplitPart::new(1, a),
        SplitPart {
            filament: Some(2),
            ..SplitPart::new(1, c)
        },
    ];
    let (out, report) = write_split(
        &d,
        &parts,
        &SplitOptions {
            plate_mode: PlateMode::PerFilament,
            ..SplitOptions::default()
        },
    )
    .unwrap();
    assert_eq!(report.warnings.len(), 1, "no plates in this format");
    let r = doc(&out);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    assert_eq!(r.structure(), Structure::Prusa);
    let b = r.build_objects().unwrap();
    assert_eq!(
        b.iter()
            .map(|x| (x.name.clone().unwrap(), x.extruder))
            .collect::<Vec<_>>(),
        vec![
            ("Quader – Teil 1".to_owned(), Some(1)),
            ("Quader – Teil 2".to_owned(), Some(2))
        ]
    );
    assert_eq!(b[0].transform, Transform::translation([100., 100., 0.]));
    let first = r.resolve_object(b[0].object_id).unwrap();
    assert_eq!(first.mesh.tri_attr, vec![2, 2, 1, 1, 1, 1]);
    assert_eq!(first.columns[0].name, "slic3rpe:mmu_segmentation");
    assert!(
        !r.package.contains("Metadata/thumbnail.png")
            && !r
                .package
                .contains("Metadata/Slic3r_PE_layer_heights_profile.txt")
    );
    assert_eq!(
        r.package.get("Metadata/Slic3r_PE.config"),
        d.package.get("Metadata/Slic3r_PE.config")
    );
    assert_eq!(read_part_origins(&r).unwrap().unwrap().1.len(), 2);
}

#[test]
fn plain_3mf_from_meshes_and_units() {
    let m = cuboid([0., 0., 0.], [25.4, 25.4, 25.4]);
    let d = Document::from_meshes(&[("Zoll & Würfel", &m)]).unwrap();
    assert_eq!(d.structure(), Structure::Core);
    assert!(
        check_consistency(&d).is_empty(),
        "{:?}",
        check_consistency(&d)
    );
    let again = doc(&d.write().unwrap());
    assert_eq!(
        again.build_objects().unwrap()[0].name.as_deref(),
        Some("Zoll & Würfel")
    );
    assert_eq!(again.resolve_object(1).unwrap().mesh.positions, m.positions);

    // A file in inches: resolved meshes are millimetres, and parts are written back in inches.
    let mut inch = d.clone();
    let root = inch.root_model_path().to_owned();
    let part = inch.model_mut(&root).unwrap();
    part.root_attrs[0].1 = "inch".into();
    for o in part.objects_mut() {
        for v in &mut o.mesh_mut().unwrap().vertices {
            *v = [v[0] / 25.4, v[1] / 25.4, v[2] / 25.4];
        }
    }
    part.build_mut()
        .elements_mut()
        .next()
        .unwrap()
        .set_attr("transform", "1 0 0 0 1 0 0 0 1 2 0 0");
    let inch = doc(&inch.write().unwrap());
    let o = inch.resolve_object(1).unwrap();
    assert!((o.mesh.signed_volume() - 25.4f64.powi(3)).abs() < 1e-6);
    assert_eq!(
        inch.build_objects().unwrap()[0]
            .transform
            .apply([0., 0., 0.]),
        [50.8, 0., 0.]
    );
    let (a, b) = halves(&o.mesh, 6);
    let (out, _) = write_split(
        &inch,
        &[SplitPart::new(1, a.clone()), SplitPart::new(1, b)],
        &SplitOptions::default(),
    )
    .unwrap();
    let r = doc(&out);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    let b = r.build_objects().unwrap();
    let first = r.resolve_object(b[0].object_id).unwrap();
    for (p, q) in first.mesh.positions.iter().zip(&a.positions) {
        assert!((0..3).all(|k| (p[k] - q[k]).abs() < 1e-9));
    }
    assert_eq!(b[0].transform.apply([0., 0., 0.]), [50.8, 0., 0.]);
}

#[test]
fn bad_requests_are_errors() {
    let d = doc(&bambu_project());
    let parts = cube_parts(&d);
    let opts = SplitOptions::default();
    assert!(write_split(&d, &[], &opts).is_err());
    assert!(write_split(&d, &[SplitPart::new(99, parts[0].mesh.clone())], &opts).is_err());
    assert!(write_split(
        &d,
        &[SplitPart::new(2, splitter_mesh::Mesh::default())],
        &opts
    )
    .is_err());
    let mut broken = parts[0].clone();
    broken.mesh.triangles[0] = [0, 1, 99];
    assert!(write_split(&d, &[broken], &opts).is_err());
    let mut nan = parts[0].clone();
    nan.mesh.positions[0][0] = f64::NAN;
    assert!(write_split(&d, &[nan], &opts).is_err());
    let mut short = parts[0].clone();
    short.columns = vec![TriColumn::new("paint_color", 1)];
    assert!(write_split(&d, &[short], &opts).is_err());
    let mut plate = parts[0].clone();
    plate.plate = Some(2);
    assert!(write_split(&d, &[plate], &SplitOptions::plate_per_colour()).is_err());
    let mut zero = parts[0].clone();
    zero.filament = Some(0);
    assert!(write_split(&d, &[zero], &opts).is_err());
}

#[test]
fn mirrored_components_keep_outward_orientation() {
    let d = doc(&bambu_project());
    let mut m = d.clone();
    let root = m.root_model_path().to_owned();
    let part = m.model_mut(&root).unwrap();
    for o in part.objects_mut() {
        for c in &mut o.children {
            if let splitter_3mf::model::ObjectChild::Components(el) = c {
                el.elements_mut()
                    .next()
                    .unwrap()
                    .set_attr("transform", "-1 0 0 0 1 0 0 0 1 3 0 0");
            }
        }
    }
    let m = doc(&m.write().unwrap());
    let cube = m.resolve_object(2).unwrap();
    assert!(
        (cube.mesh.signed_volume() - 8000.0).abs() < 1e-9,
        "mirroring re-winds the triangles"
    );
    assert_eq!(
        cube.mesh.bounding_box().unwrap(),
        ([-7., -10., -10.], [13., 10., 10.])
    );
}

/// Bambu Studio 1.x wrote the whole object into the sub-model and referred to it from the
/// build item with `p:path`; the root model has no resources at all.
fn old_bambu_project() -> Vec<u8> {
    let cube = cuboid([0., 0., 0.], [10., 10., 10.]);
    let attrs = r#"unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:slic3rpe="http://schemas.slic3r.org/3mf/2017/06" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06" requiredextensions="p""#;
    let root = format!(
        "<?xml version='1.0' encoding='UTF-8'?>\n<model {attrs}>\n <metadata name=\"Application\">BambuStudio-01.05.00.61</metadata>\n <resources/>\n <build>\n  <item objectid=\"2\" p:path=\"/3D/Objects/wabe.stl_1.model\" transform=\"1 0 0 0 1 0 0 0 1 120 120 0\" printable=\"1\"/>\n </build>\n</model>\n"
    );
    let sub = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model {attrs}>\n <resources>\n  <object id=\"1\" type=\"model\">\n{}  </object>\n  <object id=\"2\" p:uuid=\"00000001-41cb-4c03-9d28-80fed5dfa1dc\" type=\"model\">\n   <components>\n    <component objectid=\"1\" transform=\"1 0 0 0 1 0 0 0 1 0 0 0\"/>\n   </components>\n  </object>\n </resources>\n <build/>\n</model>\n",
        mesh_xml(&cube, &[(0, "paint_color", "8")])
    );
    let settings = r#"<?xml version="1.0" encoding="UTF-8"?>
<config>
  <object id="2">
    <metadata key="name" value="wabe.stl"/>
    <metadata key="extruder" value="4"/>
    <part id="1" subtype="normal_part">
      <metadata key="name" value="wabe.stl"/>
      <metadata key="matrix" value="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/>
    </part>
  </object>
  <plate>
    <metadata key="plater_id" value="1"/>
    <metadata key="plater_name" value=""/>
    <metadata key="locked" value="false"/>
    <metadata key="gcode_file" value="Metadata/plate_1.gcode"/>
    <metadata key="thumbnail_file" value="Metadata/plate_1.png"/>
    <model_instance>
      <metadata key="object_id" value="2"/>
      <metadata key="instance_id" value="0"/>
    </model_instance>
  </plate>
</config>
"#;
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n <Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\n <Default Extension=\"png\" ContentType=\"image/png\"/>\n</Types>\n";
    let rel = |target: &str| {
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n <Relationship Target=\"{target}\" Id=\"rel-1\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>\n</Relationships>\n")
    };
    let settings_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n <Relationship Target=\"/Metadata/plate_1.gcode\" Id=\"rel-1\" Type=\"http://schemas.bambulab.com/package/2021/gcode\"/>\n</Relationships>\n";
    let project = r##"{"filament_colour":["#C0C0C0","#000000","#F72323","#000000"],"printable_area":["0x0","256x0","256x256","0x256"]}"##;
    let e = |n: &str, d: &[u8]| splitter_3mf::Entry::new(n, d.to_vec());
    splitter_3mf::Package::new(vec![
        e("[Content_Types].xml", types.as_bytes()),
        e("Metadata/plate_1.png", PNG),
        e("3D/3dmodel.model", root.as_bytes()),
        e(
            "3D/_rels/3dmodel.model.rels",
            rel("/3D/Objects/wabe.stl_1.model").as_bytes(),
        ),
        e("3D/Objects/wabe.stl_1.model", sub.as_bytes()),
        e("Metadata/project_settings.config", project.as_bytes()),
        e("Metadata/model_settings.config", settings.as_bytes()),
        e(
            "Metadata/_rels/model_settings.config.rels",
            settings_rels.as_bytes(),
        ),
        e("_rels/.rels", rel("/3D/3dmodel.model").as_bytes()),
    ])
    .write()
    .unwrap()
}

#[test]
fn old_bambu_layout_with_item_path() {
    let d = doc(&old_bambu_project());
    assert_eq!(d.structure(), Structure::Bambu);
    let b = d.build_objects().unwrap();
    assert_eq!(
        (
            b.len(),
            b[0].model_path.as_str(),
            b[0].name.as_deref(),
            b[0].plate,
            b[0].extruder
        ),
        (
            1,
            "3D/Objects/wabe.stl_1.model",
            Some("wabe.stl"),
            Some(1),
            Some(4)
        )
    );
    let o = d.resolve_object(2).unwrap();
    assert!((o.mesh.signed_volume() - 1000.0).abs() < 1e-9);
    assert_eq!(o.mesh.tri_attr[..2], [2, 4]);
    // The unsliced project names a G-code file that is not in the archive; Bambu Studio writes it so.
    assert_eq!(check_consistency(&d), Vec::<String>::new());
    let again = doc(&d.write_reserialized().unwrap());
    assert_eq!(compare(&d, &again, Level::Content), Vec::<String>::new());

    let (a, c) = halves(&o.mesh, 6);
    let (out, report) = write_split(
        &d,
        &[SplitPart::new(2, a), SplitPart::new(2, c)],
        &SplitOptions::plate_per_colour(),
    )
    .unwrap();
    let r = doc(&out);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    assert!(plate_position_mismatches(&r).is_empty());
    assert!(
        !r.package.contains("3D/Objects/wabe.stl_1.model"),
        "the emptied sub-model is removed"
    );
    assert!(report
        .removed_entries
        .iter()
        .any(|e| e == "Metadata/plate_1.png"));
    let b = r.build_objects().unwrap();
    assert_eq!(
        b.iter()
            .map(|x| (
                x.name.clone().unwrap(),
                x.model_path.clone(),
                x.plate,
                x.extruder
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                "wabe.stl – Teil 1".to_owned(),
                "3D/3dmodel.model".to_owned(),
                Some(1),
                Some(4)
            ),
            (
                "wabe.stl – Teil 2".to_owned(),
                "3D/3dmodel.model".to_owned(),
                Some(1),
                Some(4)
            ),
        ]
    );
    let s = r.model_settings().unwrap().unwrap();
    assert!(!s.plates[0].metadata.iter().any(|(k, _)| k == "gcode_file"));
    let rels = String::from_utf8(
        r.package
            .get("Metadata/_rels/model_settings.config.rels")
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(!rels.contains("gcode"));
}

#[test]
fn split_result_exports_as_stl_and_obj() {
    use splitter_3mf::export::{document_parts, mtl, obj, stl_zip};
    let d = doc(&bambu_project());
    let (out, _) = write_split(&d, &cube_parts(&d), &SplitOptions::plate_per_colour()).unwrap();
    let r = doc(&out);
    let parts = document_parts(&r, true).unwrap();
    assert_eq!(parts.len(), 3);
    let export: Vec<_> = parts.iter().map(|p| p.as_export()).collect();
    let zip = splitter_3mf::Package::read(&stl_zip(&export).unwrap(), &Limits::small()).unwrap();
    assert_eq!(
        zip.names().collect::<Vec<_>>(),
        vec![
            "Keil.stl",
            "Würfel & Co – Teil 1.stl",
            "Würfel & Co – Teil 2.stl"
        ]
    );
    let stl = splitter_mesh::io::stl::read_stl(
        zip.get("Keil.stl").unwrap(),
        &splitter_mesh::io::ReadOptions::default(),
    )
    .unwrap();
    assert!((stl.signed_volume() - 800.0).abs() < 1e-3);
    let text = String::from_utf8(obj(&export, Some("teile.mtl")).unwrap()).unwrap();
    assert_eq!(text.matches("\no ").count(), 3);
    assert!(text.contains("usemtl filament_2"));
    assert!(String::from_utf8(mtl(&r.filaments()))
        .unwrap()
        .contains("newmtl filament_3"));
}

#[test]
fn every_part_object_carries_a_splitter_origin_record() {
    use splitter_3mf::origin::{origin_parts, OriginLocation, OriginRecord, IDENTITY_ROWS};
    let d = doc(&bambu_project());
    let (out, report) =
        write_split(&d, &cube_parts(&d), &SplitOptions::plate_per_colour()).unwrap();
    let r = doc(&out);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    let ids: Vec<u32> = report.parts.iter().map(|p| p.object_id).collect();
    let parts: Vec<_> = origin_parts(&r)
        .unwrap()
        .into_iter()
        .filter(|p| ids.contains(&p.object_id))
        .collect();
    assert_eq!(parts.len(), 2);
    let model = parts[0].record.as_ref().unwrap().model.clone();
    for (k, p) in parts.iter().enumerate() {
        let rec = p.record.as_ref().expect("valid record");
        assert_eq!(p.location, Some(OriginLocation::ModelMetadata));
        assert_eq!(
            (
                rec.v,
                rec.model.as_str(),
                rec.part.clone(),
                rec.index,
                rec.count
            ),
            (1, model.as_str(), format!("p{k}"), k as u32, 2)
        );
        assert_eq!(rec.transform, IDENTITY_ROWS);
        assert_eq!(rec.source_object.as_deref(), Some("Würfel & Co"));
        assert!(
            rec.check.unwrap().matches(&p.mesh),
            "fingerprint fits the mesh read back"
        );
        assert_eq!(
            OriginRecord::parse(p.raw.as_ref().unwrap()).as_ref(),
            Some(rec)
        );
    }
    // The same text in the slicer settings, which survive saving in Bambu Studio/OrcaSlicer.
    let s = r.model_settings().unwrap().unwrap();
    for p in &parts {
        let o = s.objects.iter().find(|o| o.id == p.object_id).unwrap();
        let v = o
            .metadata
            .iter()
            .find(|(k, _)| k == "splitter:origin")
            .unwrap();
        assert_eq!(Some(&v.1), p.raw.as_ref());
    }
    // Deterministic: the same split gives the same records; another split another run id.
    let (again, _) = write_split(&d, &cube_parts(&d), &SplitOptions::plate_per_colour()).unwrap();
    assert_eq!(again, out);
    let mut other = cube_parts(&d);
    other.swap(0, 1);
    let (o2, rep2) = write_split(&d, &other, &SplitOptions::default()).unwrap();
    assert_ne!(rep2.parts[0].origin, report.parts[0].origin);
    let rec2 = OriginRecord::parse(&rep2.parts[0].origin).unwrap();
    assert_ne!(rec2.model, model);
    // Splitting a split part again does not copy the old record.
    let r2 = doc(&o2);
    let first = rep2.parts[0].object_id;
    let m = r2.resolve_object(first).unwrap().mesh;
    let (a, b) = halves(&m, m.triangles.len() / 2);
    let (o3, rep3) = write_split(
        &r2,
        &[SplitPart::new(first, a), SplitPart::new(first, b)],
        &SplitOptions {
            run_id: Some("lauf-3".into()),
            ..SplitOptions::default()
        },
    )
    .unwrap();
    let r3 = doc(&o3);
    assert_eq!(check_consistency(&r3), Vec::<String>::new());
    let s3 = r3.model_settings().unwrap().unwrap();
    for w in &rep3.parts {
        let rec = OriginRecord::parse(&w.origin).unwrap();
        assert_eq!(rec.model, format!("lauf-3/{first}"));
        let o = s3.objects.iter().find(|o| o.id == w.object_id).unwrap();
        assert_eq!(
            o.metadata
                .iter()
                .filter(|(k, _)| k == "splitter:origin")
                .count(),
            1
        );
    }
}

#[test]
fn origin_record_falls_back_to_the_settings_and_works_without_them() {
    use splitter_3mf::model::{ObjectChild, Resource};
    use splitter_3mf::origin::{origin_parts, OriginLocation};
    let d = doc(&bambu_project());
    let (out, report) = write_split(&d, &cube_parts(&d), &SplitOptions::default()).unwrap();
    let mut r = doc(&out);
    // A slicer that drops foreign core metadata: only the settings entry remains.
    let root = r.root_model_path().to_owned();
    let m = r.model_mut(&root).unwrap();
    for res in m.resources_mut() {
        if let Resource::Object(o) = res {
            o.children.retain(|c| !matches!(c, ObjectChild::Other(_)));
        }
    }
    let r = doc(&r.write().unwrap());
    let parts = origin_parts(&r).unwrap();
    let p = parts
        .iter()
        .find(|p| p.object_id == report.parts[0].object_id)
        .unwrap();
    assert_eq!(p.location, Some(OriginLocation::ModelSettings));
    assert_eq!(p.raw.as_deref(), Some(report.parts[0].origin.as_str()));

    // What Bambu Studio 2.9 keeps when it saves: neither entry, but model-level metadata. The
    // collection is assigned by fingerprint, also when the object ids change.
    let mut r = r;
    let settings = String::from_utf8(
        r.package
            .get("Metadata/model_settings.config")
            .unwrap()
            .to_vec(),
    )
    .unwrap()
    .lines()
    .filter(|l| !l.contains("splitter:origin"))
    .collect::<Vec<_>>()
    .join("\n");
    r.package
        .set("Metadata/model_settings.config", settings.into_bytes());
    let r = doc(&r.write().unwrap());
    let parts = origin_parts(&r).unwrap();
    for w in &report.parts {
        let p = parts.iter().find(|p| p.object_id == w.object_id).unwrap();
        assert_eq!(p.location, Some(OriginLocation::Collection));
        assert_eq!(p.raw.as_deref(), Some(w.origin.as_str()));
    }
    // An object whose mesh no longer fits gets no record.
    assert!(parts
        .iter()
        .filter(|p| !report.parts.iter().any(|w| w.object_id == p.object_id))
        .all(|p| p.raw.is_none()));

    // Plain 3MF (no slicer settings): the record sits in the model.
    let cube = cuboid([0., 0., 0.], [10., 10., 10.]);
    let plain = Document::from_meshes(&[("Block", &cube)]).unwrap();
    let plain = doc(&plain.write().unwrap());
    let id = plain.build_objects().unwrap()[0].object_id;
    let (a, b) = halves(&cube, 6);
    let (out, _) = write_split(
        &plain,
        &[SplitPart::new(id, a), SplitPart::new(id, b)],
        &SplitOptions::default(),
    )
    .unwrap();
    let r = doc(&out);
    assert_eq!(check_consistency(&r), Vec::<String>::new());
    let parts = origin_parts(&r).unwrap();
    assert_eq!(parts.len(), 2);
    assert!(parts
        .iter()
        .all(|p| p.location == Some(OriginLocation::ModelMetadata)
            && p.record
                .as_ref()
                .is_some_and(|x| x.check.unwrap().matches(&p.mesh))));
    let text = String::from_utf8(r.package.get(r.root_model_path()).unwrap().to_vec()).unwrap();
    assert!(text.contains("xmlns:splitter=\"urn:x-modell-splitter:3mf:origin:1\""));
    assert!(
        text.contains("<metadata name=\"splitter:origin\" preserve=\"1\">{&quot;v&quot;:1")
            || text.contains("<metadata name=\"splitter:origin\" preserve=\"1\">{\"v\":1")
    );
}

#[test]
fn retain_objects_keeps_one_figure_of_a_bambu_project() {
    let d = doc(&bambu_project());
    let kept = splitter_3mf::select::retain_objects(d, &[4].into_iter().collect()).unwrap();
    let again = doc(&kept.write().unwrap());
    let objects = again.build_objects().unwrap();
    assert_eq!(objects.len(), 1);
    assert_eq!(objects[0].object_id, 4);
    assert_eq!(objects[0].name.as_deref(), Some("Keil"));
    // The plate of the kept figure stays, the other figure's model part is gone with its records.
    assert_eq!(objects[0].plate, Some(2));
    assert!(!again.package.contains("3D/Objects/object_1.model"));
    assert!(again.package.contains("3D/Objects/object_2.model"));
    let settings = String::from_utf8(
        again
            .package
            .get("Metadata/model_settings.config")
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(!settings.contains("Würfel"));
    assert!(settings.contains("Keil"));
    assert!(
        !String::from_utf8_lossy(again.package.get("3D/_rels/3dmodel.model.rels").unwrap())
            .contains("object_1.model")
    );
    assert_eq!(check_consistency(&again), Vec::<String>::new());
}

/// A tetrahedron that stands on its tip: the only point near the bed is a single vertex.
fn tip_down_part(source: u32) -> SplitPart {
    let mesh = splitter_mesh::Mesh::new(
        vec![[0., 0., -5.], [-5., -5., 5.], [5., -5., 5.], [0., 5., 5.]],
        vec![[0, 2, 1], [0, 3, 2], [0, 1, 3], [1, 2, 3]],
    );
    SplitPart::new(source, mesh)
}

/// The `enable_support` values of every written object, in file order.
fn written_support_flags(d: &Document, parts: &[SplitPart]) -> Vec<Vec<String>> {
    let (r, report) = apply_split(d.clone(), parts, &SplitOptions::default()).unwrap();
    let r = doc(&r.write().unwrap());
    let s = r.model_settings().unwrap().unwrap();
    report
        .parts
        .iter()
        .map(|w| {
            let o = s.objects.iter().find(|o| o.id == w.object_id).unwrap();
            o.metadata
                .iter()
                .filter(|(k, _)| k == "enable_support")
                .map(|(_, v)| v.clone())
                .collect()
        })
        .collect()
}

#[test]
fn part_standing_on_a_point_gets_supports_switched_on() {
    let d = doc(&bambu_project());
    let flags = written_support_flags(&d, &[tip_down_part(2)]);
    assert_eq!(flags, vec![vec!["1".to_string()]]);
}

#[test]
fn part_with_a_broad_foot_keeps_the_supports_setting_untouched() {
    let d = doc(&bambu_project());
    let flags = written_support_flags(&d, &cube_parts(&d));
    assert!(flags.iter().all(Vec::is_empty), "{flags:?}");
}

#[test]
fn explicit_supports_setting_of_the_source_object_wins() {
    let mut pkg = splitter_3mf::Package::read(&bambu_project(), &Limits::small()).unwrap();
    let cfg = String::from_utf8(pkg.get("Metadata/model_settings.config").unwrap().to_vec())
        .unwrap()
        .replacen(
            r#"<metadata key="layer_height" value="0.12"/>"#,
            r#"<metadata key="layer_height" value="0.12"/><metadata key="enable_support" value="0"/>"#,
            1,
        );
    assert!(cfg.contains(r#"key="enable_support" value="0""#));
    pkg.set("Metadata/model_settings.config", cfg.into_bytes());
    let d = doc(&pkg.write().unwrap());
    let flags = written_support_flags(&d, &[tip_down_part(2)]);
    assert_eq!(flags, vec![vec!["0".to_string()]]);
}

#[test]
fn run4_empty_component_dag_is_bounded_and_cancellable() {
    let mut pkg = splitter_3mf::Package::read(&bambu_project(), &Limits::small()).unwrap();
    let mut xml = String::from(r#"<model xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1" type="model"><mesh><vertices/><triangles/></mesh></object>"#);
    for id in 2..=13 {
        xml += &format!("<object id=\"{id}\" type=\"model\"><components>");
        for _ in 0..4 { xml += &format!("<component objectid=\"{}\"/>", id - 1); }
        xml += "</components></object>";
    }
    xml += "</resources><build><item objectid=\"13\"/></build></model>";
    pkg.set("3D/3dmodel.model", xml.into_bytes());
    pkg.remove("Metadata/model_settings.config");
    let limits = Limits { max_component_depth: 16, max_component_instances: 100, ..Limits::small() };
    let doc = Document::read_with(&pkg.write().unwrap(), &limits).unwrap();
    let visits = std::cell::Cell::new(0);
    let result = doc.resolve_object_in_cancellable("3D/3dmodel.model", 13, &|| {
        visits.set(visits.get() + 1);
        false
    });
    assert!(matches!(result, Err(splitter_3mf::Error::LimitExceeded { what: "component instances", limit: 100 })));
    // One callback per visit and emitted part; never expand the entire DAG.
    assert!(visits.get() <= 201);
    assert!(matches!(doc.resolve_object_in_cancellable("3D/3dmodel.model", 13, &|| true), Err(splitter_3mf::Error::Cancelled)));
}

#[test]
fn run4_skipped_parts_count_toward_resolved_triangle_budget() {
    let limits = Limits { max_resolved_triangles: 12, ..Limits::small() };
    let doc = Document::read_with(&prusa_project(), &limits).unwrap();
    assert!(matches!(doc.resolve_object(1), Err(splitter_3mf::Error::LimitExceeded { what: "triangles of a resolved object", .. })));
}

//! Property and fuzz tests: whatever the input, reading returns a value or an error, never a
//! panic; whatever was read is written back unchanged; split parts add up to the original.

mod common;

use common::*;
use proptest::prelude::*;
use splitter_3mf::json::Json;
use splitter_3mf::model::{self, Counters, TriColumn};
use splitter_3mf::verify::{check_consistency, compare, Level};
use splitter_3mf::{
    paint, write_split, xml, Document, Entry, Limits, Package, PlateMode, SplitOptions, SplitPart,
    Transform,
};
use splitter_mesh::Mesh;

fn limits() -> Limits {
    Limits::small()
}

fn arb_text() -> impl Strategy<Value = String> {
    // Printable text including everything XML must escape, and some non-ASCII.
    proptest::collection::vec(
        prop_oneof![
            Just('<'),
            Just('>'),
            Just('&'),
            Just('"'),
            Just('\''),
            Just(' '),
            Just('\n'),
            Just('\t'),
            Just('ä'),
            Just('–'),
            Just('😀'),
            proptest::char::range('a', 'z'),
            proptest::char::range('0', '9')
        ],
        0..24,
    )
    .prop_map(|v| v.into_iter().collect())
}

fn arb_paint() -> impl Strategy<Value = Option<String>> {
    prop_oneof![
        3 => Just(None),
        2 => (1u32..40).prop_map(paint::encode_leaf),
        1 => "[0-9A-F]{1,40}".prop_map(Some),
    ]
}

fn arb_mesh() -> impl Strategy<Value = Mesh> {
    (3usize..40).prop_flat_map(|nv| {
        let coord = prop_oneof![
            (-1.0e4f64..1.0e4),
            any::<i16>().prop_map(f64::from),
            Just(0.0),
            Just(-0.0),
            Just(1.0e-7),
            Just(123456.789012345)
        ];
        (
            proptest::collection::vec([coord.clone(), coord.clone(), coord], nv),
            proptest::collection::vec([0..nv as u32, 0..nv as u32, 0..nv as u32], 1..60),
        )
            .prop_map(|(p, t)| Mesh::new(p, t))
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    #[test]
    fn xml_parser_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let _ = xml::parse(&bytes, "fuzz.xml", &limits());
        let _ = model::parse(&bytes, "fuzz.model", &limits(), &mut Counters::default());
    }

    #[test]
    fn xml_like_text_never_panics(s in "(<[a-z:]{0,4}( [a-z:]{1,3}=\"[^\"]{0,5}\")?/?>|</[a-z:]{0,3}>|&[a-z#0-9]{0,5};|<!\\[CDATA\\[|\\]\\]>|<!--|-->|<\\?|\\?>|<!DOCTYPE|[a-z \"'=]{0,3}){0,30}") {
        if let Ok(doc) = xml::parse(s.as_bytes(), "fuzz.xml", &limits()) {
            // Whatever parses is written and read back equal.
            let again = xml::parse(&xml::write(&doc), "fuzz.xml", &limits()).unwrap();
            prop_assert_eq!(doc.root, again.root);
        }
        let wrapped = format!("<model><resources><object id=\"1\"><mesh>{s}</mesh></object></resources></model>");
        let _ = model::parse(wrapped.as_bytes(), "fuzz.model", &limits(), &mut Counters::default());
    }

    #[test]
    fn xml_tree_roundtrip(name in "[a-z][a-z0-9]{0,5}(:[a-z]{1,4})?", attrs in proptest::collection::vec(("[a-z]{1,6}", arb_text()), 0..5), text in arb_text(), comment in "[a-z ]{0,10}") {
        let mut el = xml::XmlElement::new(&name);
        for (i, (k, v)) in attrs.iter().enumerate() {
            el.attrs.push((format!("{k}{i}"), v.clone()));
        }
        let mut child = xml::XmlElement::new("c");
        if !text.is_empty() {
            child.children.push(xml::XmlNode::Text(text.clone()));
        }
        el.children.push(xml::XmlNode::Element(child));
        el.children.push(xml::XmlNode::Comment(comment));
        el.children.push(xml::XmlNode::CData(text));
        let doc = xml::XmlDocument { decl: Some(xml::DEFAULT_DECL.to_owned()), root: el, ..Default::default() };
        let again = xml::parse(&xml::write(&doc), "t.xml", &limits()).unwrap();
        prop_assert_eq!(doc, again);
    }

    #[test]
    fn json_and_paint_never_panic(s in ".{0,80}", hex in "[0-9A-Fa-fG]{0,60}") {
        if let Some(v) = Json::parse(&s) {
            prop_assert_eq!(Json::parse(&v.to_text()), Some(v));
        }
        let _ = paint::area_shares(&hex);
        if let Some(shares) = paint::area_shares(&hex) {
            let sum: f64 = shares.iter().map(|s| s.1).sum();
            prop_assert!((sum - 1.0).abs() < 1e-9);
            prop_assert!(paint::dominant_state(&hex).is_some());
        }
        let _ = Transform::parse(&s);
    }

    #[test]
    fn zip_reader_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..600)) {
        let _ = Package::read(&bytes, &limits());
        let _ = Document::read_with(&bytes, &limits());
    }

    /// A valid project with bytes of the archive overwritten: error or document, never a panic.
    #[test]
    fn damaged_archives_never_panic(edits in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..12), bambu in any::<bool>()) {
        let mut bytes = if bambu { bambu_project() } else { prusa_project() };
        for (i, b) in &edits {
            let k = i.index(bytes.len());
            bytes[k] = *b;
        }
        if let Ok(doc) = Document::read_with(&bytes, &limits()) {
            let _ = doc.build_objects();
            let _ = check_consistency(&doc);
            let _ = doc.write_reserialized();
        }
    }

    /// A valid project with bytes inside the XML parts overwritten (the archive itself stays valid).
    #[test]
    fn damaged_parts_never_panic(edits in proptest::collection::vec((any::<prop::sample::Index>(), any::<prop::sample::Index>(), prop_oneof![Just(b'<'), Just(b'>'), Just(b'"'), Just(b'&'), Just(b'9'), Just(b'-'), Just(b' '), any::<u8>()]), 1..8), bambu in any::<bool>()) {
        let mut pkg = Package::read(&if bambu { bambu_project() } else { prusa_project() }, &limits()).unwrap();
        for (e, i, b) in &edits {
            let k = e.index(pkg.entries.len());
            if !pkg.entries[k].data.is_empty() {
                let at = i.index(pkg.entries[k].data.len());
                pkg.entries[k].data[at] = *b;
            }
        }
        if let Ok(doc) = Document::from_package(pkg, &limits()) {
            let _ = doc.model_settings();
            let _ = check_consistency(&doc);
            if let Ok(builds) = doc.build_objects() {
                for b in builds {
                    if let Ok(o) = doc.resolve_object(b.object_id) {
                        // Splitting a damaged project must not panic either.
                        let _ = write_split(&doc, &[SplitPart::new(b.object_id, o.mesh)], &SplitOptions::plate_per_colour());
                    }
                }
            }
            if let Ok(out) = doc.write_reserialized() {
                let _ = Document::read_with(&out, &limits());
            }
        }
    }

    /// Any mesh with any names and paint: written, read, written again without any change.
    #[test]
    fn model_roundtrip(meshes in proptest::collection::vec((arb_text(), arb_mesh()), 1..4), paints in proptest::collection::vec(arb_paint(), 60)) {
        let refs: Vec<(&str, &Mesh)> = meshes.iter().map(|(n, m)| (n.as_str(), m)).collect();
        let mut doc = Document::from_meshes(&refs).unwrap();
        let root = doc.root_model_path().to_owned();
        for o in doc.model_mut(&root).unwrap().objects_mut() {
            let mesh = o.mesh_mut().unwrap();
            let n = mesh.triangles.len();
            mesh.tri_columns.push(TriColumn::from_values("paint_color", paints.iter().take(n).map(|p| p.as_deref())));
        }
        let bytes = doc.write().unwrap();
        let read = Document::read_with(&bytes, &limits()).unwrap();
        for (i, (name, mesh)) in meshes.iter().enumerate() {
            let o = read.resolve_object(i as u32 + 1).unwrap();
            // Exact: every coordinate bit and every index.
            prop_assert_eq!(o.mesh.positions.iter().flatten().map(|c| c.to_bits()).collect::<Vec<_>>(), mesh.positions.iter().flatten().map(|c| c.to_bits()).collect::<Vec<_>>());
            prop_assert_eq!(&o.mesh.triangles, &mesh.triangles);
            prop_assert_eq!(o.name.as_deref(), Some(name.as_str()));
            let want: Vec<Option<&str>> = paints.iter().take(mesh.triangles.len()).map(|p| p.as_deref()).collect();
            let got: Vec<Option<&str>> = match o.columns.first() {
                Some(c) => c.iter().collect(),
                None => vec![None; mesh.triangles.len()],
            };
            prop_assert_eq!(got, want);
        }
        let again = Document::read_with(&read.write_reserialized().unwrap(), &limits()).unwrap();
        prop_assert_eq!(compare(&read, &again, Level::Content), Vec::<String>::new());
        prop_assert!(check_consistency(&read).is_empty());
    }

    /// Any partition of an object into parts, any plate mode: the file is consistent and the
    /// parts, put back to their recorded origin, are exactly the original triangles.
    #[test]
    fn split_parts_add_up_to_the_original(assign in proptest::collection::vec(0usize..4, 12), mode in 0u8..3, single in any::<bool>(), bambu in any::<bool>(), fil in proptest::collection::vec(proptest::option::of(1u32..5), 4)) {
        let doc = Document::read_with(&if bambu { bambu_project() } else { prusa_project() }, &limits()).unwrap();
        let source = if bambu { 2 } else { 1 };
        let original = doc.resolve_object(source).unwrap();
        let origin = doc.build_objects().unwrap().into_iter().find(|b| b.object_id == source).unwrap().transform;
        let mut parts = Vec::new();
        for (k, filament) in fil.iter().enumerate() {
            let tris: Vec<[u32; 3]> = original.mesh.triangles.iter().zip(&assign).filter(|(_, a)| **a == k).map(|(t, _)| *t).collect();
            if tris.is_empty() {
                continue;
            }
            parts.push(SplitPart { filament: *filament, ..SplitPart::new(source, Mesh::new(original.mesh.positions.clone(), tris)) });
        }
        let options = SplitOptions {
            plate_mode: [PlateMode::Keep, PlateMode::PerFilament, PlateMode::PerPart][mode as usize],
            single_colour: single,
            ..SplitOptions::default()
        };
        let (bytes, report) = write_split(&doc, &parts, &options).unwrap();
        let read = Document::read_with(&bytes, &limits()).unwrap();
        prop_assert_eq!(check_consistency(&read), Vec::<String>::new());
        prop_assert!(splitter_3mf::verify::plate_position_mismatches(&read).is_empty());
        prop_assert_eq!(report.parts.len(), parts.len());
        let (_, origins) = splitter_3mf::read_part_origins(&read).unwrap().unwrap();
        let mut got = Vec::new();
        for o in &origins {
            got.extend(world_triangles(&read.resolve_object(o.object_id).unwrap().mesh, &o.origin_transform));
        }
        got.sort_unstable();
        prop_assert_eq!(got, world_triangles(&original.mesh, &origin));
        // Entries nobody understands are still there, byte for byte.
        if bambu {
            prop_assert_eq!(read.package.get("Metadata/zukunft_unbekannt.bin"), doc.package.get("Metadata/zukunft_unbekannt.bin"));
            prop_assert_eq!(read.package.get("Metadata/project_settings.config"), doc.package.get("Metadata/project_settings.config"));
        }
    }
}

#[test]
fn zip_with_hostile_names_is_refused() {
    // Entry names are checked on reading, wherever the archive came from.
    for name in [
        "../../etc/passwd",
        "/etc/passwd",
        "C:/Windows/x",
        "a\\..\\b",
    ] {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        use std::io::Write;
        z.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"x").unwrap();
        let bytes = z.finish().unwrap().into_inner();
        assert!(
            matches!(
                Package::read(&bytes, &limits()),
                Err(splitter_3mf::Error::UnsafePath(_))
            ),
            "{name}"
        );
    }
    let dup = Package::new(vec![Entry::new("a", vec![1]), Entry::new("a", vec![2])]);
    assert!(dup.write().is_err());
}

#[test]
fn deep_and_huge_documents_hit_limits_not_memory() {
    // A model whose triangle list is far larger than the limit, highly compressible.
    let mut xml = String::from("<model><resources><object id=\"1\"><mesh><vertices><vertex x=\"0\" y=\"0\" z=\"0\"/></vertices><triangles>");
    for _ in 0..300_000 {
        xml.push_str("<triangle v1=\"0\" v2=\"0\" v3=\"0\"/>");
    }
    xml.push_str(
        "</triangles></mesh></object></resources><build><item objectid=\"1\"/></build></model>",
    );
    let pkg = Package::new(vec![Entry::new("3D/3dmodel.model", xml.into_bytes())]);
    let bytes = pkg.write().unwrap();
    let mut l = Limits::small();
    l.max_ratio = u64::MAX;
    assert!(matches!(
        Document::read_with(&bytes, &l),
        Err(splitter_3mf::Error::LimitExceeded {
            what: "triangles",
            ..
        })
    ));
    assert!(matches!(
        Document::read_with(&bytes, &Limits::small()),
        Err(splitter_3mf::Error::LimitExceeded { .. })
    ));
    // Components that reference each other in a cycle, and a chain that multiplies geometry.
    let cyc = "<model><resources><object id=\"1\"><components><component objectid=\"2\"/></components></object><object id=\"2\"><components><component objectid=\"1\"/></components></object></resources><build><item objectid=\"1\"/></build></model>";
    let d = Document::from_package(
        Package::new(vec![Entry::new(
            "3D/3dmodel.model",
            cyc.as_bytes().to_vec(),
        )]),
        &Limits::small(),
    )
    .unwrap();
    assert!(d.resolve_object(1).is_err());
    let mut bomb = String::from("<model><resources><object id=\"1\"><mesh><vertices><vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/></vertices><triangles>");
    bomb.push_str(&"<triangle v1=\"0\" v2=\"1\" v3=\"2\"/>".repeat(1000));
    bomb.push_str("</triangles></mesh></object>");
    for id in 2..8 {
        bomb.push_str(&format!(
            "<object id=\"{id}\"><components>{}</components></object>",
            format!("<component objectid=\"{}\"/>", id - 1).repeat(20)
        ));
    }
    bomb.push_str("</resources><build><item objectid=\"7\"/></build></model>");
    let d = Document::from_package(
        Package::new(vec![Entry::new("3D/3dmodel.model", bomb.into_bytes())]),
        &Limits::small(),
    )
    .unwrap();
    assert!(
        matches!(
            d.resolve_object(7),
            Err(splitter_3mf::Error::LimitExceeded { .. })
        ),
        "20^6 copies of 1000 triangles must be refused"
    );
}

//! Synthetic projects in the layout the slicers write, built by hand for the tests.
#![allow(dead_code)]

use splitter_3mf::{Compression, Entry, Package};
use splitter_mesh::Mesh;

pub const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];

/// Axis-aligned box, outward oriented.
pub fn cuboid(lo: [f64; 3], hi: [f64; 3]) -> Mesh {
    let p = vec![
        [lo[0], lo[1], lo[2]],
        [hi[0], lo[1], lo[2]],
        [hi[0], hi[1], lo[2]],
        [lo[0], hi[1], lo[2]],
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ];
    let t = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    Mesh::new(p, t)
}

pub fn mesh_xml(mesh: &Mesh, paint: &[(usize, &str, &str)]) -> String {
    let mut s = String::from("   <mesh>\n    <vertices>\n");
    for v in &mesh.positions {
        s += &format!(
            "     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>\n",
            v[0], v[1], v[2]
        );
    }
    s += "    </vertices>\n    <triangles>\n";
    for (i, t) in mesh.triangles.iter().enumerate() {
        s += &format!(
            "     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"",
            t[0], t[1], t[2]
        );
        for (k, name, value) in paint {
            if *k == i {
                s += &format!(" {name}=\"{value}\"");
            }
        }
        s += "/>\n";
    }
    s += "    </triangles>\n   </mesh>\n";
    s
}

const BAMBU_ROOT_ATTRS: &str = r#"unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:BambuStudio="http://schemas.bambulab.com/package/2021" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06" requiredextensions="p""#;

fn bambu_sub_model(id: u32, mesh: &Mesh, paint: &[(usize, &str, &str)]) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model {BAMBU_ROOT_ATTRS}>\n <metadata name=\"BambuStudio:3mfVersion\">1</metadata>\n <resources>\n  <object id=\"{id}\" p:UUID=\"0001000{id}-81cb-4c03-9d28-80fed5dfa1dc\" type=\"model\">\n{}  </object>\n </resources>\n <build/>\n</model>\n",
        mesh_xml(mesh, paint)
    )
}

/// The cube of the Bambu test project: 20 mm, centred on the origin, the top painted with
/// filament 2, one side with filament 3, one triangle subdivided.
pub fn painted_cube() -> (Mesh, Vec<(usize, &'static str, &'static str)>) {
    let m = cuboid([-10., -10., -10.], [10., 10., 10.]);
    (
        m,
        vec![
            (2, "paint_color", "8"),
            (3, "paint_color", "8"),
            (4, "paint_color", "0C"),
            (5, "paint_color", "84443"),
            (6, "paint_supports", "4"),
        ],
    )
}

/// A project like Bambu Studio writes it: two objects ("Würfel & Co" painted on plate 1,
/// "Keil" on plate 2), plate pictures, sliced data, cut information, and two entries no
/// slicer knows.
pub fn bambu_project() -> Vec<u8> {
    let (cube, paint) = painted_cube();
    let wedge = cuboid([-5., -5., 0.], [5., 5., 8.]);
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<model {BAMBU_ROOT_ATTRS}>
 <metadata name="Application">BambuStudio-02.00.03.54</metadata>
 <metadata name="BambuStudio:3mfVersion">1</metadata>
 <metadata name="Title">Test &amp; Probe</metadata>
 <resources>
  <object id="2" p:UUID="00000002-61cb-4c03-9d28-80fed5dfa1dc" type="model">
   <components>
    <component p:path="/3D/Objects/object_1.model" objectid="1" p:UUID="00010000-b206-40ff-9872-83e8017abed1" transform="1 0 0 0 1 0 0 0 1 0 0 0"/>
   </components>
  </object>
  <object id="4" p:UUID="00000004-61cb-4c03-9d28-80fed5dfa1dc" type="model">
   <components>
    <component p:path="/3D/Objects/object_2.model" objectid="3" p:UUID="00020000-b206-40ff-9872-83e8017abed1" transform="1 0 0 0 1 0 0 0 1 0 0 0"/>
   </components>
  </object>
 </resources>
 <build p:UUID="2c7c17d8-22b5-4d84-8835-1976022ea369">
  <item objectid="2" p:UUID="00000002-b1ec-4553-aec9-835e5b724bb4" transform="1 0 0 0 1 0 0 0 1 128 128 10" printable="1"/>
  <item objectid="4" p:UUID="00000004-b1ec-4553-aec9-835e5b724bb4" transform="1 0 0 0 1 0 0 0 1 435.2 128 0" printable="1"/>
 </build>
</model>
"#
    );
    let settings = r#"<?xml version="1.0" encoding="UTF-8"?>
<config>
  <object id="2">
    <metadata key="name" value="Würfel &amp; Co"/>
    <metadata key="extruder" value="1"/>
    <metadata key="layer_height" value="0.12"/>
    <metadata face_count="12"/>
    <part id="1" subtype="normal_part">
      <metadata key="name" value="Würfel &amp; Co"/>
      <metadata key="matrix" value="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/>
      <metadata key="source_file" value="wuerfel.stl"/>
      <mesh_stat face_count="12" edges_fixed="0" degenerate_facets="0" facets_removed="0" facets_reversed="0" backwards_edges="0"/>
    </part>
  </object>
  <object id="4">
    <metadata key="name" value="Keil"/>
    <metadata key="extruder" value="2"/>
    <metadata face_count="12"/>
    <part id="3" subtype="normal_part">
      <metadata key="name" value="Keil"/>
      <metadata key="matrix" value="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/>
      <mesh_stat face_count="12" edges_fixed="0" degenerate_facets="0" facets_removed="0" facets_reversed="0" backwards_edges="0"/>
    </part>
  </object>
  <plate>
    <metadata key="plater_id" value="1"/>
    <metadata key="plater_name" value="Bunt"/>
    <metadata key="locked" value="false"/>
    <metadata key="bed_type" value="textured_plate"/>
    <metadata key="thumbnail_file" value="Metadata/plate_1.png"/>
    <metadata key="thumbnail_no_light_file" value="Metadata/plate_no_light_1.png"/>
    <metadata key="top_file" value="Metadata/top_1.png"/>
    <metadata key="pick_file" value="Metadata/pick_1.png"/>
    <metadata key="gcode_file" value="Metadata/plate_1.gcode"/>
    <model_instance>
      <metadata key="object_id" value="2"/>
      <metadata key="instance_id" value="0"/>
      <metadata key="identify_id" value="463"/>
    </model_instance>
  </plate>
  <plate>
    <metadata key="plater_id" value="2"/>
    <metadata key="plater_name" value=""/>
    <metadata key="locked" value="true"/>
    <metadata key="thumbnail_file" value="Metadata/plate_2.png"/>
    <model_instance>
      <metadata key="object_id" value="4"/>
      <metadata key="instance_id" value="0"/>
      <metadata key="identify_id" value="480"/>
    </model_instance>
  </plate>
  <assemble>
   <assemble_item object_id="2" instance_id="0" transform="1 0 0 0 1 0 0 0 1 128 128 10" offset="0 0 0" />
   <assemble_item object_id="4" instance_id="0" transform="1 0 0 0 1 0 0 0 1 128 128 20" offset="0 0 0" />
  </assemble>
</config>
"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Target="/3D/3dmodel.model" Id="rel-1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
 <Relationship Target="/Metadata/plate_1.png" Id="rel-2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail"/>
 <Relationship Target="/Metadata/plate_1.png" Id="rel-4" Type="http://schemas.bambulab.com/package/2021/cover-thumbnail-middle"/>
 <Relationship Target="/Metadata/plate_1_small.png" Id="rel-5" Type="http://schemas.bambulab.com/package/2021/cover-thumbnail-small"/>
</Relationships>
"#;
    let model_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Target="/3D/Objects/object_1.model" Id="rel-1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
 <Relationship Target="/3D/Objects/object_2.model" Id="rel-2" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;
    let types = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
 <Default Extension="png" ContentType="image/png"/>
 <Default Extension="gcode" ContentType="text/x.gcode"/>
</Types>
"#;
    let project = r##"{"filament_colour":["#FFFFFF","#00AE42","#F72323"],"filament_type":["PLA","PLA","PETG"],"filament_settings_id":["Bambu PLA Basic @BBL X1C","Bambu PLA Basic @BBL X1C","Generic PETG"],"printable_area":["0x0","256x0","256x256","0x256"],"printer_model":"Bambu Lab X1 Carbon"}"##;
    let slice_info = r##"<?xml version="1.0" encoding="UTF-8"?>
<config>
  <header>
    <header_item key="X-BBL-Client-Type" value="slicer"/>
    <header_item key="X-BBL-Client-Version" value="02.00.03.54"/>
  </header>
  <plate>
    <metadata key="index" value="1"/>
    <metadata key="prediction" value="1234"/>
    <object identify_id="463" name="Würfel &amp; Co" skipped="false" />
    <filament id="1" tray_info_idx="GFA00" type="PLA" color="#FFFFFF" used_m="1.2" used_g="3.5" />
  </plate>
</config>
"##;
    let cut = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<objects>\n <object id=\"1\">\n  <cut_id id=\"0\" check_sum=\"1\" connectors_cnt=\"0\"/>\n </object>\n <object id=\"2\">\n  <cut_id id=\"0\" check_sum=\"1\" connectors_cnt=\"0\"/>\n </object>\n</objects>\n";
    let mut entries: Vec<Entry> = Vec::new();
    let mut add = |name: &str, data: &[u8]| entries.push(Entry::new(name, data.to_vec()));
    add("[Content_Types].xml", types.as_bytes());
    for n in [
        "plate_1.png",
        "plate_1_small.png",
        "plate_2.png",
        "plate_2_small.png",
        "plate_no_light_1.png",
        "top_1.png",
        "pick_1.png",
    ] {
        add(&format!("Metadata/{n}"), PNG);
    }
    add("Metadata/plate_1.json", b"{\"bbox_all\":[1,2,3,4]}");
    add("3D/3dmodel.model", root.as_bytes());
    add("3D/_rels/3dmodel.model.rels", model_rels.as_bytes());
    add(
        "3D/Objects/object_1.model",
        bambu_sub_model(1, &cube, &paint).as_bytes(),
    );
    add(
        "3D/Objects/object_2.model",
        bambu_sub_model(3, &wedge, &[]).as_bytes(),
    );
    add("Metadata/project_settings.config", project.as_bytes());
    add("Metadata/model_settings.config", settings.as_bytes());
    add("Metadata/cut_information.xml", cut.as_bytes());
    add("Metadata/slice_info.config", slice_info.as_bytes());
    add("Metadata/plate_1.gcode", b"; sliced\nG1 X1\n");
    add(
        "Metadata/plate_1.gcode.md5",
        b"0123456789ABCDEF0123456789ABCDEF",
    );
    add(
        "Auxiliaries/Model Pictures/foto.webp",
        &[0u8, 159, 146, 150, 255, 1, 2],
    );
    add("Metadata/zukunft_unbekannt.bin", &[9u8, 8, 7, 0, 255]);
    add("_rels/.rels", rels.as_bytes());
    entries[1].compression = Compression::Stored;
    Package::new(entries).write().unwrap()
}

/// A project like PrusaSlicer writes it: one object with two volumes (the second one a
/// modifier), multi-material paint, one instance.
pub fn prusa_project() -> Vec<u8> {
    let a = cuboid([0., 0., 0.], [10., 10., 10.]);
    let b = cuboid([2., 2., 2.], [4., 4., 4.]);
    let mut both = a.clone();
    let base = both.positions.len() as u32;
    both.positions.extend(b.positions.iter());
    both.triangles.extend(
        b.triangles
            .iter()
            .map(|t| [t[0] + base, t[1] + base, t[2] + base]),
    );
    let model = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:slic3rpe="http://schemas.slic3r.org/3mf/2017/06">
 <metadata name="slic3rpe:Version3mf">1</metadata>
 <metadata name="slic3rpe:MmPaintingVersion">1</metadata>
 <metadata name="Application">PrusaSlicer-2.8.0</metadata>
 <resources>
  <object id="1" type="model">
{}  </object>
 </resources>
 <build>
  <item objectid="1" transform="1 0 0 0 1 0 0 0 1 100 100 0" printable="1"/>
 </build>
</model>
"#,
        mesh_xml(
            &both,
            &[
                (0, "slic3rpe:mmu_segmentation", "8"),
                (1, "slic3rpe:mmu_segmentation", "8"),
                (2, "slic3rpe:custom_supports", "4")
            ]
        )
    );
    let config = r#"<?xml version="1.0" encoding="UTF-8"?>
<config>
 <object id="1" instances_count="1">
  <metadata type="object" key="name" value="Quader"/>
  <metadata type="object" key="extruder" value="1"/>
  <volume firstid="0" lastid="11">
   <metadata type="volume" key="name" value="Quader"/>
   <metadata type="volume" key="volume_type" value="ModelPart"/>
   <metadata type="volume" key="matrix" value="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/>
   <mesh edges_fixed="0" degenerate_facets="0" facets_removed="0" facets_reversed="0" backwards_edges="0"/>
  </volume>
  <volume firstid="12" lastid="23">
   <metadata type="volume" key="name" value="Bereich"/>
   <metadata type="volume" key="volume_type" value="ParameterModifier"/>
   <metadata type="volume" key="matrix" value="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/>
   <metadata type="volume" key="extruder" value="2"/>
   <mesh edges_fixed="0" degenerate_facets="0" facets_removed="0" facets_reversed="0" backwards_edges="0"/>
  </volume>
 </object>
</config>
"#;
    let ini = "; generated by PrusaSlicer 2.8.0\n\n; extruder_colour = #FF8000;#DB5182\n; filament_colour = #FF8000;#DB5182\n; filament_type = PLA;PETG\n; layer_height = 0.2\n";
    let types = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
 <Default Extension="png" ContentType="image/png"/>
</Types>
"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Target="/3D/3dmodel.model" Id="rel-1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
 <Relationship Target="/Metadata/thumbnail.png" Id="rel-2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail"/>
</Relationships>
"#;
    let entries = vec![
        Entry::new("[Content_Types].xml", types.as_bytes().to_vec()),
        Entry::new("_rels/.rels", rels.as_bytes().to_vec()),
        Entry::new("Metadata/thumbnail.png", PNG.to_vec()),
        Entry::new("3D/3dmodel.model", model.into_bytes()),
        Entry::new("Metadata/Slic3r_PE.config", ini.as_bytes().to_vec()),
        Entry::new(
            "Metadata/Slic3r_PE_model.config",
            config.as_bytes().to_vec(),
        ),
        Entry::new(
            "Metadata/Slic3r_PE_layer_heights_profile.txt",
            b"object_id=1|0;0.2;10;0.2\n".to_vec(),
        ),
    ];
    Package::new(entries).write().unwrap()
}

/// Splits a mesh into the triangles below and above a triangle index (not watertight; enough for file tests).
pub fn halves(mesh: &Mesh, at: usize) -> (Mesh, Mesh) {
    let take = |range: std::ops::Range<usize>| {
        let mut m = Mesh::new(
            mesh.positions.clone(),
            mesh.triangles[range.clone()].to_vec(),
        );
        if !mesh.tri_attr.is_empty() {
            m.tri_attr = mesh.tri_attr[range].to_vec();
        }
        m
    };
    (take(0..at), take(at..mesh.triangles.len()))
}

/// All triangles of a mesh under a transform as sorted corner lists, for comparing geometry independent of indexing.
pub fn world_triangles(mesh: &Mesh, t: &splitter_3mf::Transform) -> Vec<[[i64; 3]; 3]> {
    let q = |p: [f64; 3]| {
        let w = t.apply(p);
        [
            (w[0] * 1e6).round() as i64,
            (w[1] * 1e6).round() as i64,
            (w[2] * 1e6).round() as i64,
        ]
    };
    let mut v: Vec<[[i64; 3]; 3]> = (0..mesh.triangles.len())
        .map(|i| {
            let c = mesh.corners(i);
            let mut tri = [q(c[0]), q(c[1]), q(c[2])];
            // Rotate to a canonical start corner, keeping the winding.
            let k = (0..3).min_by_key(|&k| tri[k]).unwrap();
            tri.rotate_left(k);
            tri
        })
        .collect();
    v.sort_unstable();
    v
}

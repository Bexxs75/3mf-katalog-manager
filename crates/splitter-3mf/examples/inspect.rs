//! Prints what the reader sees in one file and where a regenerated copy differs.
//! `cargo run --release --example inspect -- file.3mf`

use splitter_3mf::model::{ModelChild, Resource};
use splitter_3mf::verify::{check_consistency, plate_position_mismatches};
use splitter_3mf::{Document, Limits};

fn clip(s: String) -> String {
    s.chars().take(700).collect()
}

fn main() {
    let path = std::env::args().nth(1).expect("file");
    let bytes = std::fs::read(&path).expect("read");
    let doc = match Document::read_with(&bytes, &Limits::default()) {
        Ok(d) => d,
        Err(e) => {
            println!("READ ERROR: {e}");
            return;
        }
    };
    println!(
        "structure {:?}, application {:?}, root {}",
        doc.structure(),
        doc.application(),
        doc.root_model_path()
    );
    for e in &doc.package.entries {
        println!("  entry {:>10} {}", e.data.len(), e.name);
    }
    for p in doc.model_paths() {
        let m = doc.model(p).unwrap();
        println!(
            "model {p}: root attrs {:?}",
            m.root_attrs
                .iter()
                .map(|a| a.0.as_str())
                .collect::<Vec<_>>()
        );
        for o in m.objects() {
            println!(
                "  object attrs {:?} mesh {:?} components {:?}",
                o.attrs,
                o.mesh().map(|x| (
                    x.vertices.len(),
                    x.triangles.len(),
                    x.tri_columns
                        .iter()
                        .map(|c| (c.name.clone(), c.count()))
                        .collect::<Vec<_>>()
                )),
                o.components().map(|c| c.len())
            );
        }
        println!(
            "  items {:?}",
            m.items().map(|i| i
                .iter()
                .map(|x| (x.object_id, x.path.clone()))
                .collect::<Vec<_>>())
        );
    }
    println!(
        "builds: {:?}",
        doc.build_objects().map(|b| b
            .iter()
            .map(|x| (
                x.object_id,
                x.instance_id,
                x.name.clone(),
                x.plate,
                x.extruder
            ))
            .collect::<Vec<_>>())
    );
    println!(
        "filaments: {:?}",
        doc.filaments()
            .iter()
            .map(|f| (f.index, f.colour.clone(), f.material.clone()))
            .collect::<Vec<_>>()
    );
    println!("grid: {:?}", doc.plate_grid());
    println!("plate mismatches: {:?}", plate_position_mismatches(&doc));
    println!("consistency: {:?}", check_consistency(&doc));
    let again = Document::read_with(
        &doc.write_reserialized().expect("write"),
        &Limits::default(),
    )
    .expect("re-read");
    for p in doc.model_paths() {
        let (a, b) = (doc.model(p).unwrap(), again.model(p).unwrap());
        if a == b {
            continue;
        }
        println!("DIFF in {p}");
        if a.root_attrs != b.root_attrs {
            println!(" root attrs:\n  {:?}\n  {:?}", a.root_attrs, b.root_attrs);
        }
        if (&a.decl, &a.before, &a.after) != (&b.decl, &b.before, &b.after) {
            println!(
                " prolog/epilog: {:?} / {:?}",
                (&a.decl, &a.before, &a.after),
                (&b.decl, &b.before, &b.after)
            );
        }
        if a.children.len() != b.children.len() {
            println!(" child count {} / {}", a.children.len(), b.children.len());
        }
        for (ca, cb) in a.children.iter().zip(&b.children) {
            if ca == cb {
                continue;
            }
            match (ca, cb) {
                (
                    ModelChild::Resources { items: ia, .. },
                    ModelChild::Resources { items: ib, .. },
                ) => {
                    println!(" resources differ: {} / {} items", ia.len(), ib.len());
                    for (ra, rb) in ia.iter().zip(ib) {
                        if ra != rb {
                            match (ra, rb) {
                                (Resource::Object(oa), Resource::Object(ob)) => {
                                    println!(
                                        "  object {:?}: attrs equal {}, children {} / {}",
                                        oa.id(),
                                        oa.attrs == ob.attrs,
                                        oa.children.len(),
                                        ob.children.len()
                                    );
                                    for (xa, xb) in oa.children.iter().zip(&ob.children) {
                                        if xa != xb {
                                            println!(
                                                "   child:\n    {}\n    {}",
                                                clip(format!("{xa:?}")),
                                                clip(format!("{xb:?}"))
                                            );
                                        }
                                    }
                                }
                                _ => println!(
                                    "  resource:\n   {}\n   {}",
                                    clip(format!("{ra:?}")),
                                    clip(format!("{rb:?}"))
                                ),
                            }
                            break;
                        }
                    }
                }
                _ => println!(
                    " child:\n  {}\n  {}",
                    clip(format!("{ca:?}")),
                    clip(format!("{cb:?}"))
                ),
            }
        }
    }
}

//! Round trip against real slicer projects.
//!
//! `tests/data/paint_values.txt` holds paint values taken from real Bambu
//! Studio projects (values only, no geometry). The projects themselves are
//! not part of the repository: set `SPLITTER_PAINT_SAMPLES` to a folder with
//! `.3mf` files to check them completely.

use splitter_paint::report::analyze_model;
use splitter_paint::{decode, encode};
use std::io::Read;

#[test]
fn real_paint_values_come_back_byte_for_byte() {
    let values = include_str!("data/paint_values.txt");
    let mut count = 0;
    let mut longest = 0;
    for value in values
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let tree =
            decode(value).unwrap_or_else(|e| panic!("{e}: {}", &value[..value.len().min(60)]));
        assert_eq!(encode(&tree), value);
        let shares: f64 = tree.area_shares().iter().map(|(_, share)| share).sum();
        assert!((shares - 1.0).abs() < 1e-9);
        count += 1;
        longest = longest.max(value.len());
    }
    assert!(count >= 1000, "only {count} values");
    println!("{count} real paint values, longest {longest} digits");
}

#[test]
fn sample_projects_round_trip() {
    let Some(folder) = std::env::var_os("SPLITTER_PAINT_SAMPLES") else {
        println!("SPLITTER_PAINT_SAMPLES is not set, real projects were NOT checked");
        return;
    };
    let mut paths: Vec<_> = std::fs::read_dir(&folder)
        .expect("sample folder")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("3mf")))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no .3mf in the sample folder");
    let (mut files, mut values, mut split) = (0, 0, 0);
    for path in &paths {
        let mut archive =
            zip::ZipArchive::new(std::fs::File::open(path).expect("open")).expect("zip");
        let entries: Vec<String> = archive
            .file_names()
            .filter_map(Result::ok)
            .map(|n| n.into_owned())
            .filter(|n| n.to_ascii_lowercase().ends_with(".model"))
            .collect();
        for entry in entries {
            let mut xml = String::new();
            archive
                .by_name(&entry)
                .expect("entry")
                .read_to_string(&mut xml)
                .expect("utf-8");
            for attribute in [
                "paint_color",
                "paint_supports",
                "paint_seam",
                "paint_fuzzy_skin",
                "slic3rpe:mmu_segmentation",
            ] {
                if !xml.contains(&format!(" {attribute}=")) {
                    continue;
                }
                let report = analyze_model(&xml, attribute);
                let place = format!("{} {entry} {attribute}", path.display());
                assert_eq!(report.undecodable, 0, "{place}: {:?}", report.errors);
                assert_eq!(report.identical, report.painted, "{place}");
                assert!(report.document_identical, "{place}");
                assert!(
                    report.area_error < 1e-9 && report.state_area_error < 1e-9,
                    "{place}: {} {}",
                    report.area_error,
                    report.state_area_error
                );
                assert_eq!(report.meshes_opened, 0, "{place}");
                values += report.painted;
                split += report.split;
            }
        }
        files += 1;
    }
    println!("{files} projects, {values} paint values ({split} subdivided) byte-identical after decode and encode");
}

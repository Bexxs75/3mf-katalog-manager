use super::*;
use serde_json::json;
use std::io::Cursor;

#[test]
fn messages_have_the_documented_wire_shape() {
    let result = Message::Result {
        id: 3,
        data: json!({"pong": true}),
    };
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        json!({"type": "result", "id": 3, "data": {"pong": true}})
    );
    let progress = Message::Progress {
        id: 4,
        progress: Progress {
            done: 10,
            total: Some(20),
            stage: "read".into(),
        },
    };
    assert_eq!(
        serde_json::to_value(&progress).unwrap(),
        json!({"type": "progress", "id": 4, "done": 10, "total": 20, "stage": "read"})
    );
    let error = Message::Error {
        id: None,
        error: EngineError::new(ErrorKind::LineTooLong).param("max", 5),
    };
    assert_eq!(
        serde_json::to_value(&error).unwrap(),
        json!({"type": "error", "id": null, "error": {"code": "line_too_long", "messageKey": "splitterErrLineTooLong", "params": {"max": "5"}}})
    );
    for message in [result, progress, error] {
        let line = encode_line(&message);
        assert!(line.ends_with('\n') && !line[..line.len() - 1].contains('\n'));
        assert_eq!(serde_json::from_str::<Message>(&line).unwrap(), message);
    }
}

#[test]
fn requests_without_args_parse() {
    let request: Request = serde_json::from_str(r#"{"id":1,"cmd":"ping"}"#).unwrap();
    assert_eq!(
        request,
        Request {
            id: 1,
            cmd: "ping".into(),
            args: Value::Null
        }
    );
    assert_eq!(encode_line(&request), "{\"id\":1,\"cmd\":\"ping\"}\n");
}

#[test]
fn error_codes_are_stable_and_unknown_codes_still_parse() {
    for kind in ErrorKind::ALL {
        let text = serde_json::to_value(kind).unwrap();
        assert_eq!(text, json!(kind.as_str()));
        assert!(kind.message_key().starts_with("splitterErr"));
        assert_eq!(serde_json::from_value::<ErrorKind>(text).unwrap(), *kind);
    }
    assert_eq!(
        serde_json::from_value::<ErrorKind>(json!("something_new")).unwrap(),
        ErrorKind::Unknown
    );
    let keys: std::collections::HashSet<_> =
        ErrorKind::ALL.iter().map(|k| k.message_key()).collect();
    assert_eq!(keys.len(), ErrorKind::ALL.len());
}

#[test]
fn skipped_sections_change_the_message_only_for_new_enclosed_cut_errors() {
    let error = EngineError::new(ErrorKind::NothingToCut).param("skipped", 3);
    assert_eq!(error.message_key, "splitterErrNoEnclosedSection");
    let mut wire = serde_json::to_value(&error).unwrap();
    assert_eq!(wire["code"], "nothing_to_cut");
    assert_eq!(wire["params"]["skipped"], "3");
    wire["messageKey"] = json!("splitterErrNothingToCut");
    let legacy: EngineError = serde_json::from_value(wire).unwrap();
    assert_eq!(legacy.message_key, "splitterErrNothingToCut");
    assert_eq!(error.param("skipped", 0).message_key, legacy.message_key);
}

#[test]
fn negotiation_picks_the_highest_common_version() {
    let r = |min, max| ProtocolRange { min, max };
    assert_eq!(negotiate(r(1, 3), r(2, 5)), Some(3));
    assert_eq!(negotiate(r(1, 1), r(1, 1)), Some(1));
    assert_eq!(negotiate(r(1, 2), r(3, 4)), None);
    assert_eq!(negotiate(r(3, 4), r(1, 2)), None);
}

#[test]
fn line_reader_splits_limits_and_resynchronises() {
    let input = b"short\r\nexactly10!\nthis line is too long\nafter\nlast-without-newline";
    let mut reader = std::io::BufReader::with_capacity(4, Cursor::new(&input[..]));
    assert_eq!(
        read_line_limited(&mut reader, 10).unwrap(),
        Line::Complete(b"short".to_vec())
    );
    assert_eq!(
        read_line_limited(&mut reader, 10).unwrap(),
        Line::Complete(b"exactly10!".to_vec())
    );
    assert_eq!(read_line_limited(&mut reader, 10).unwrap(), Line::TooLong);
    assert_eq!(
        read_line_limited(&mut reader, 10).unwrap(),
        Line::Complete(b"after".to_vec())
    );
    assert_eq!(read_line_limited(&mut reader, 10).unwrap(), Line::TooLong);
    assert_eq!(read_line_limited(&mut reader, 10).unwrap(), Line::Eof);
    let mut empty = Cursor::new(&b"\n"[..]);
    assert_eq!(
        read_line_limited(&mut empty, 10).unwrap(),
        Line::Complete(Vec::new())
    );
    assert_eq!(read_line_limited(&mut empty, 10).unwrap(), Line::Eof);
}

#[test]
fn paths_never_reach_the_log() {
    assert_eq!(
        redact_paths("cannot open /home/user/secret.3mf now"),
        "cannot open <path> now"
    );
    assert_eq!(redact_paths(r"failed C:\Users\me\x.stl"), "failed <path>");
    assert_eq!(redact_paths("D:relative too"), "<path> too");
    assert_eq!(redact_paths("plain words stay"), "plain words stay");
}

#[test]
fn truncation_respects_character_boundaries() {
    let mut text = "ääää".to_string();
    truncate_utf8(&mut text, 3);
    assert_eq!(text, "ä");
    let detail = EngineError::new(ErrorKind::Io).detail("x".repeat(500));
    assert_eq!(detail.detail.unwrap().len(), 200);
}

/// The interface keeps one text per engine error. This list is what its
/// dictionary test reads, so a new error kind cannot reach users untranslated.
const MESSAGE_KEY_LIST: &str = include_str!("../../../src/lib/splitterErrorKeys.json");

fn message_key_list_json() -> String {
    let keys: Vec<String> = ErrorKind::ALL
        .iter()
        .map(|k| format!("  \"{}\"", k.message_key()))
        .collect();
    format!("[\n{}\n]\n", keys.join(",\n"))
}

#[test]
fn message_key_list_matches_the_error_kinds() {
    // A Windows checkout may turn the file's line ends into CRLF.
    assert_eq!(
        MESSAGE_KEY_LIST.replace("\r\n", "\n"),
        message_key_list_json(),
        "src/lib/splitterErrorKeys.json is out of date; run `cargo test -p splitter-protocol regenerate_message_key_list -- --ignored`"
    );
}

#[test]
#[ignore]
fn regenerate_message_key_list() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../src/lib/splitterErrorKeys.json");
    std::fs::write(path, message_key_list_json()).unwrap();
}

#[test]
fn cut_requests_have_the_documented_wire_shape() {
    let args: CutPlaneArgs = serde_json::from_value(json!({
        "input": "/tmp/in.stl", "outputDir": "/tmp/out",
        "planes": [{"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0]}]
    }))
    .unwrap();
    // Capping is the default: an uncapped part is not printable.
    assert!(args.cap);
    assert!(!args.separate_pieces);
    assert_eq!(args.planes[0].origin, [0.0, 0.0, 5.0]);
    let part = CutPartInfo {
        part_id: None,
        object_id: None,
        caps: vec![],
        file: "part-01.stl".into(),
        triangles: 12,
        volume_mm3: 1.5,
        bbox_min: [0.0; 3],
        bbox_max: [1.0; 3],
        sides: vec![1, -1],
        watertight: true,
    };
    let value = serde_json::to_value(&part).unwrap();
    assert_eq!(value["volumeMm3"], json!(1.5));
    assert_eq!(value["bboxMin"], json!([0.0, 0.0, 0.0]));
    assert_eq!(value["sides"], json!([1, -1]));
}

#[test]
fn planes_normalise_and_reject_what_is_no_plane() {
    let plane = CutPlane {
        origin: [1.0, 2.0, 3.0],
        normal: [0.0, 0.0, 4.0],
        region: None,
    }
    .normalized()
    .unwrap();
    assert_eq!(plane.normal, [0.0, 0.0, 1.0]);
    assert!((plane.distance([5.0, 5.0, 10.0]) - 7.0).abs() < 1e-12);
    assert!(plane.distance([0.0, 0.0, 0.0]) < 0.0);
    assert!(CutPlane {
        origin: [0.0; 3],
        normal: [0.0; 3],
        region: None,
    }
    .normalized()
    .is_none());
    assert!(CutPlane {
        origin: [f64::NAN, 0.0, 0.0],
        normal: [1.0, 0.0, 0.0],
        region: None,
    }
    .normalized()
    .is_none());
    assert!(CutPlane {
        origin: [0.0; 3],
        normal: [f64::INFINITY, 0.0, 0.0],
        region: None,
    }
    .normalized()
    .is_none());
}

#[test]
fn v2_additions_keep_v1_results_readable() {
    let value = json!({"parts":[{"file":"part-01.stl","triangles":12,"volumeMm3":1,
        "bboxMin":[0,0,0],"bboxMax":[1,1,1],"sides":[1],"watertight":true}],
        "backend":"legacy 1","exact":true,"capped":true});
    let result: CutPlaneResult = serde_json::from_value(value).unwrap();
    assert_eq!(result.run_id, None);
    assert_eq!(result.parts[0].part_id, None);
    assert_eq!(result.parts[0].object_id, None);
    assert!(result.parts[0].caps.is_empty());
    assert_eq!(
        negotiate(ProtocolRange { min: 1, max: 1 }, ProtocolRange::SUPPORTED),
        Some(1)
    );
    assert_eq!(
        negotiate(ProtocolRange { min: 1, max: 2 }, ProtocolRange::SUPPORTED),
        Some(2)
    );
    let caps: Capabilities =
        serde_json::from_value(json!({"commands":[],"geometry":null})).unwrap();
    assert!(caps.formats.is_empty());
    let args = json!({"input":"/source.3mf","outputDir":"/out","planes":[],"outputFormat":"3mf"});
    assert_eq!(
        serde_json::from_value::<CutPlaneArgs>(args)
            .unwrap()
            .output_format,
        Some(OutputFormat::ThreeMf)
    );
}

#[test]
fn mesh_operations_wire_defaults_and_strict_options() {
    let repair: RepairMeshArgs =
        serde_json::from_value(json!({"input":"/a.stl", "output_dir":"/out", "object_id":7}))
            .unwrap();
    assert_eq!(repair.object_id, Some(7));
    assert!(matches!(repair.hole_fill, HoleFill::All));
    assert!(matches!(
        repair.intersections,
        Intersections::UnionThenVoxel
    ));
    assert!(serde_json::from_value::<RepairMeshArgs>(
        json!({"input":"/a", "outputDir":"/o", "hole_fill":"unknown"})
    )
    .is_err());
    assert!(serde_json::from_value::<SimplifyMeshArgs>(
        json!({"input":"/a", "outputDir":"/o", "keepPercent":50, "maxEror":1})
    )
    .is_err());
    let simplify: SimplifyMeshArgs = serde_json::from_value(
        json!({"input":"/a", "outputDir":"/o", "keep_percent":50, "max_error":0.1}),
    )
    .unwrap();
    let wire = serde_json::to_value(simplify).unwrap();
    assert_eq!(wire["keepPercent"], 50.0);
    assert_eq!(wire["maxError"], 0.1);
    assert!(serde_json::from_value::<AddConnectorsArgs>(
        json!({"parts":[], "pairs":[], "outputDir":"/o"})
    )
    .is_err());
}

#[test]
fn a_death_by_signal_or_failed_allocation_counts_as_out_of_memory() {
    use crate::client::ClientError;
    let crashed = |exit_code, signal| ClientError::Crashed { exit_code, signal };
    let none: [String; 0] = [];
    // The out-of-memory killer's SIGKILL, and any other signal without a panic message.
    assert!(crashed(None, Some(9)).out_of_memory(&none));
    assert!(crashed(None, Some(11)).out_of_memory(&none));
    // An allocation failure aborts with its own line, whatever the status says.
    let alloc = ["memory allocation of 2147483648 bytes failed".to_string()];
    assert!(crashed(None, Some(6)).out_of_memory(&alloc));
    assert!(crashed(Some(134), None).out_of_memory(&alloc));
    // Windows: STATUS_NO_MEMORY and STATUS_COMMIT_LIMIT.
    assert!(crashed(Some(0xC000_0017_u32 as i32), None).out_of_memory(&none));
    assert!(crashed(Some(0xC000_012D_u32 as i32), None).out_of_memory(&none));
    // A panic aborts too, but it is a bug and keeps its own message.
    let panic = ["thread 'main' panicked at src/lib.rs:1:1:".to_string()];
    assert!(!crashed(None, Some(6)).out_of_memory(&panic));
    // An ordinary exit code, an unknown end and other errors are no memory problem.
    assert!(!crashed(Some(101), None).out_of_memory(&none));
    assert!(!crashed(None, None).out_of_memory(&none));
    assert!(!ClientError::Timeout.out_of_memory(&alloc));
    assert_eq!(
        crashed(None, Some(9)).to_string(),
        "engine was ended by signal 9"
    );
    assert_eq!(
        crashed(Some(3), None).to_string(),
        "engine exited with code 3"
    );
}

#[test]
fn cut_regions_serialise_compactly_and_old_planes_stay_readable() {
    use crate::{CutRegion, MAX_REGION_MM};
    // old JSON: no region; and none is written back
    let old: CutPlane =
        serde_json::from_value(json!({"origin": [0, 0, 5], "normal": [0, 0, 1]})).unwrap();
    assert_eq!(old.region, None);
    assert_eq!(
        serde_json::to_value(old).unwrap(),
        json!({"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0]})
    );
    let plane: CutPlane = serde_json::from_value(json!({
        "origin": [0, 0, 5], "normal": [0, 0, 2],
        "region": {"shape": "rect", "width": 4, "height": 3, "centerU": 1, "rotationDeg": 45, "onlyEnclosed": true}
    }))
    .unwrap();
    let region = plane.normalized().unwrap().region.unwrap();
    assert_eq!(
        region,
        CutRegion::Rect {
            width: 4.0,
            height: 3.0,
            center_u: 1.0,
            center_v: 0.0,
            rotation_deg: 45.0,
            only_enclosed: true
        }
    );
    assert!(region.only_enclosed());
    // the flag is omitted when false
    let circle = CutRegion::Circle {
        radius: 2.0,
        center_u: 0.0,
        center_v: 0.0,
        only_enclosed: false,
    };
    assert_eq!(
        serde_json::to_value(circle).unwrap(),
        json!({"shape": "circle", "radius": 2.0, "centerU": 0.0, "centerV": 0.0})
    );
    assert!(!circle.only_enclosed());
    for bad in [
        CutRegion::Circle {
            radius: 0.0,
            center_u: 0.0,
            center_v: 0.0,
            only_enclosed: false,
        },
        CutRegion::Circle {
            radius: f64::NAN,
            center_u: 0.0,
            center_v: 0.0,
            only_enclosed: false,
        },
        CutRegion::Circle {
            radius: MAX_REGION_MM * 2.0,
            center_u: 0.0,
            center_v: 0.0,
            only_enclosed: false,
        },
        CutRegion::Rect {
            width: 1.0,
            height: -1.0,
            center_u: 0.0,
            center_v: 0.0,
            rotation_deg: 0.0,
            only_enclosed: false,
        },
        CutRegion::Rect {
            width: 1.0,
            height: 1.0,
            center_u: f64::INFINITY,
            center_v: 0.0,
            rotation_deg: 0.0,
            only_enclosed: false,
        },
    ] {
        assert!(!bad.is_valid(), "{bad:?}");
        let p = CutPlane {
            origin: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            region: Some(bad),
        };
        assert!(p.normalized().is_none());
    }
    // old results (no skippedSections) still read, and 0 is not written
    let result: crate::CutPlaneResult = serde_json::from_value(json!({
        "parts": [], "backend": "x 1", "exact": true, "capped": true}))
    .unwrap();
    assert_eq!(result.skipped_sections, 0);
    assert!(serde_json::to_value(&result)
        .unwrap()
        .get("skippedSections")
        .is_none());
}

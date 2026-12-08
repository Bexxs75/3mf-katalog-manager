use super::*;
#[test]
fn web_atomic_membership_and_bounds() {
    let mut c = db::connect_in_memory().unwrap();
    let a = db::test_insert_minimal_file(&c, "/a.3mf", None).unwrap();
    let b = db::test_insert_minimal_file(&c, "/b.3mf", None).unwrap();
    assert!(matches!(
        set_favorite(&mut c, 999, true),
        Err(WriteError::NotFound { .. }
            | WriteError::Coded {
                kind: crate::write::CodedKind::NotFound,
                ..
            })
    ));
    set_favorite(&mut c, a, true).unwrap();
    assert!(db::get_file(&c, a).unwrap().unwrap().favorite);
    assert!(set_print_status(&mut c, a, "other").is_err());
    set_print_status(&mut c, a, "printed").unwrap();
    let cid = create_collection(&mut c, &"😀".repeat(120))
        .unwrap()
        .value
        .id
        .parse()
        .unwrap();
    assert!(create_collection(&mut c, &"😀".repeat(121)).is_err());
    assert!(add_files_to_collection(&mut c, cid, &[a, 999]).is_err());
    assert!(db::list_collection_file_ids(&c, cid).unwrap().is_empty());
    add_files_to_collection(&mut c, cid, &[a, b, a]).unwrap();
    assert_eq!(db::list_collection_file_ids(&c, cid).unwrap(), vec![a, b]);
    assert!(add_tag(&mut c, a, &"😀".repeat(51)).is_err());
    add_tag(&mut c, a, &"😀".repeat(50)).unwrap();
    add_tag(&mut c, a, "Multipart").unwrap();
    assert!(db::get_file(&c, a)
        .unwrap()
        .unwrap()
        .tags
        .contains(&"mehrteilig".into()));
    let first = add_to_queue(&mut c, a).unwrap().value;
    assert_eq!(add_to_queue(&mut c, a).unwrap().value, first);
    assert!(reorder_queue(&mut c, &[(a, 10), (b, 20)]).is_err());
    assert_eq!(
        db::get_file(&c, a).unwrap().unwrap().queue_position,
        Some(first)
    );
    c.execute_batch("CREATE TRIGGER reject_position BEFORE UPDATE ON collection_files WHEN NEW.position=21 BEGIN SELECT RAISE(ABORT, 'rollback'); END;").unwrap();
    assert!(reorder_collection(&mut c, cid, &[(a, 10), (b, 21)]).is_err());
    assert_eq!(
        c.query_row(
            "SELECT position FROM collection_files WHERE file_id=?1",
            [a],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

#[test]
fn every_web_operation_succeeds_and_checks_missing_records() {
    let mut c = db::connect_in_memory().unwrap();
    let id = db::test_insert_minimal_file(&c, "/one.3mf", None).unwrap();
    let cid: i64 = create_collection(&mut c, "one")
        .unwrap()
        .value
        .id
        .parse()
        .unwrap();
    macro_rules! missing {
        ($e:expr) => {
            assert!(
                matches!(
                    $e,
                    Err(WriteError::NotFound { .. }
                        | WriteError::Coded {
                            kind: crate::write::CodedKind::NotFound,
                            ..
                        })
                ),
                stringify!($e)
            );
        };
    }
    missing!(set_print_status(&mut c, 999, "printed"));
    missing!(add_tag(&mut c, 999, "a"));
    missing!(remove_tag(&mut c, 999, "a"));
    missing!(set_license(&mut c, &[999], None));
    missing!(set_source_url(&mut c, 999, None));
    missing!(add_print_log_entry(
        &mut c,
        999,
        "2026-10-16T00:00:00.000Z".into(),
        None,
        None
    ));
    missing!(delete_print_log_entry(&mut c, 999));
    missing!(mark_file_viewed(&mut c, 999));
    missing!(add_to_queue(&mut c, 999));
    missing!(remove_from_queue(&mut c, 999));
    missing!(rename_collection(&mut c, 999, "x"));
    missing!(delete_collection(&mut c, 999));
    missing!(add_files_to_collection(&mut c, 999, &[id]));
    missing!(remove_file_from_collection(&mut c, 999, id));
    missing!(remove_file_from_collection(&mut c, cid, 999));
    missing!(reorder_collection(&mut c, 999, &[]));
    assert!(matches!(
        reorder_queue(&mut c, &[(999, 0)]),
        Err(WriteError::Invalid { .. }
            | WriteError::Coded {
                kind: crate::write::CodedKind::Invalid,
                ..
            })
    ));
    assert!(matches!(
        reorder_collection(&mut c, cid, &[(999, 0)]),
        Err(WriteError::Invalid { .. }
            | WriteError::Coded {
                kind: crate::write::CodedKind::Invalid,
                ..
            })
    ));
    add_tag(&mut c, id, "test").unwrap();
    assert_eq!(add_tag(&mut c, id, "test").unwrap().changes, 0);
    assert_eq!(remove_tag(&mut c, id, "test").unwrap().changes, 1);
    db::add_tag_to_file(&c, id, "mini").unwrap();
    remove_tag(&mut c, id, "mini").unwrap();
    assert!(db::get_file(&c, id).unwrap().unwrap().tags.is_empty());
    set_license(&mut c, &[id, id], Some("cc0")).unwrap();
    set_source_url(&mut c, id, Some(" https://example.test ".into())).unwrap();
    mark_file_viewed(&mut c, id).unwrap();
    add_to_queue(&mut c, id).unwrap();
    reorder_queue(&mut c, &[(id, 10)]).unwrap();
    remove_from_queue(&mut c, id).unwrap();
    let entry = add_print_log_entry(
        &mut c,
        id,
        "2026-10-16T00:00:00.000Z".into(),
        Some("😀".repeat(4000)),
        Some("iVBORw0KGgo=".into()),
    )
    .unwrap()
    .value;
    delete_print_log_entry(&mut c, entry.id.parse().unwrap()).unwrap();
    rename_collection(&mut c, cid, "two").unwrap();
    add_files_to_collection(&mut c, cid, &[id]).unwrap();
    reorder_collection(&mut c, cid, &[(id, 9)]).unwrap();
    remove_file_from_collection(&mut c, cid, id).unwrap();
    delete_collection(&mut c, cid).unwrap();
    let file = db::get_file(&c, id).unwrap().unwrap();
    assert_eq!(file.license.as_deref(), Some("cc0"));
    assert_eq!(file.source_url.as_deref(), Some("https://example.test"));
    assert!(file.last_viewed_at.is_some());
    assert!(file.queue_position.is_none());
}

#[test]
fn text_and_id_limits_and_license_rollback() {
    let mut c = db::connect_in_memory().unwrap();
    let id = db::test_insert_minimal_file(&c, "/one.3mf", None).unwrap();
    let cid = create_collection(&mut c, "x")
        .unwrap()
        .value
        .id
        .parse()
        .unwrap();
    assert!(rename_collection(&mut c, cid, &"é".repeat(121)).is_err());
    assert!(remove_tag(&mut c, id, &"😀".repeat(51)).is_ok());
    let url = format!("https://{}", "é".repeat(2040));
    set_source_url(&mut c, id, Some(url.clone())).unwrap();
    assert!(set_source_url(&mut c, id, Some(format!("{url}x"))).is_err());
    assert!(set_source_url(&mut c, id, Some("javascript:alert(1)".into())).is_err());
    assert!(add_print_log_entry(
        &mut c,
        id,
        "2026-10-16T00:00:00.000Z".into(),
        Some("é".repeat(4001)),
        None
    )
    .is_err());
    assert!(add_print_log_entry(
        &mut c,
        id,
        "2026-10-16T00:00:00.000Z".into(),
        None,
        Some("!".into())
    )
    .is_err());
    use base64::Engine;
    assert!(add_print_log_entry(
        &mut c,
        id,
        "2026-10-16T00:00:00.000Z".into(),
        None,
        Some(base64::engine::general_purpose::STANDARD.encode(vec![0; MAX_CUSTOM_IMAGE_BYTES + 1]))
    )
    .is_err());
    for n in [500, 501] {
        assert_eq!(set_license(&mut c, &vec![id; n], None).is_ok(), n == 500);
        assert_eq!(
            add_files_to_collection(&mut c, cid, &vec![id; n]).is_ok(),
            n == 500
        );
        add_to_queue(&mut c, id).unwrap();
        assert_eq!(reorder_queue(&mut c, &vec![(id, 0); n]).is_ok(), n == 500);
        assert_eq!(
            reorder_collection(&mut c, cid, &vec![(id, 0); n]).is_ok(),
            n == 500
        );
    }
    set_license(&mut c, &[id], Some("own")).unwrap();
    assert!(set_license(&mut c, &[id, 999], Some("cc0")).is_err());
    assert_eq!(
        db::get_file(&c, id).unwrap().unwrap().license.as_deref(),
        Some("own")
    );
    assert!(set_license(&mut c, &[id], Some(&"é".repeat(201))).is_err());
    c.execute_batch("CREATE TRIGGER no_license BEFORE UPDATE OF license ON files WHEN NEW.license='cc0' BEGIN SELECT RAISE(ABORT,'blocked'); END;").unwrap();
    assert!(set_license(&mut c, &[id], Some("cc0")).is_err());
    assert_eq!(
        db::get_file(&c, id).unwrap().unwrap().license.as_deref(),
        Some("own")
    );
}

#[test]
fn batch_insert_and_queue_roll_back_after_first_statement() {
    let mut c = db::connect_in_memory().unwrap();
    let a = db::test_insert_minimal_file(&c, "/a", None).unwrap();
    let b = db::test_insert_minimal_file(&c, "/b", None).unwrap();
    let cid = create_collection(&mut c, "x")
        .unwrap()
        .value
        .id
        .parse()
        .unwrap();
    c.execute_batch(&format!("CREATE TRIGGER stop_insert BEFORE INSERT ON collection_files WHEN NEW.file_id={b} BEGIN SELECT RAISE(ABORT,'blocked'); END;")).unwrap();
    assert!(add_files_to_collection(&mut c, cid, &[a, b]).is_err());
    assert!(db::list_collection_file_ids(&c, cid).unwrap().is_empty());
    add_to_queue(&mut c, a).unwrap();
    add_to_queue(&mut c, b).unwrap();
    c.execute_batch("CREATE TRIGGER stop_queue BEFORE UPDATE OF queue_position ON files WHEN NEW.queue_position=21 BEGIN SELECT RAISE(ABORT,'blocked'); END;").unwrap();
    assert!(reorder_queue(&mut c, &[(a, 10), (b, 21)]).is_err());
    assert_eq!(
        db::get_file(&c, a).unwrap().unwrap().queue_position,
        Some(1)
    );
}

#[test]
fn writer_open_never_creates_migrates_or_cleans() {
    let dir = crate::unique_test_dir("write_open");
    let path = dir.join("catalog.db");
    assert!(db::open_read_write(&path).is_err());
    assert!(!path.exists());
    let c = db::connect(&path).unwrap();
    let current: i64 = c
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    for version in [current - 1, current + 1] {
        c.pragma_update(None, "user_version", version).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(db::open_read_write(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
    c.pragma_update(None, "user_version", current).unwrap();
    drop(c);
    let c = db::open_read_write(&path).unwrap();
    assert_eq!(
        c.pragma_query_value(None, "foreign_keys", |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        c.pragma_query_value(None, "busy_timeout", |r| r.get::<_, i64>(0))
            .unwrap(),
        5000
    );
    drop(c);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn web_rejects_blank_names_and_tags() {
    let mut c = db::connect_in_memory().unwrap();
    let id = db::test_insert_minimal_file(&c, "/blank", None).unwrap();
    let cid = create_collection(&mut c, "original")
        .unwrap()
        .value
        .id
        .parse()
        .unwrap();
    for blank in ["", " \t\n", "\u{2003}"] {
        assert!(matches!(
            add_tag(&mut c, id, blank),
            Err(WriteError::Invalid { .. }
                | WriteError::Coded {
                    kind: crate::write::CodedKind::Invalid,
                    ..
                })
        ));
        assert!(matches!(
            remove_tag(&mut c, id, blank),
            Err(WriteError::Invalid { .. }
                | WriteError::Coded {
                    kind: crate::write::CodedKind::Invalid,
                    ..
                })
        ));
        assert!(matches!(
            create_collection(&mut c, blank),
            Err(WriteError::Invalid { .. }
                | WriteError::Coded {
                    kind: crate::write::CodedKind::Invalid,
                    ..
                })
        ));
        assert!(matches!(
            rename_collection(&mut c, cid, blank),
            Err(WriteError::Invalid { .. }
                | WriteError::Coded {
                    kind: crate::write::CodedKind::Invalid,
                    ..
                })
        ));
    }
}

#[test]
fn web_source_url_trims_before_length_and_accepts_case_insensitive_scheme() {
    let mut c = db::connect_in_memory().unwrap();
    let id = db::test_insert_minimal_file(&c, "/url", None).unwrap();
    let url = format!("HTTPS://{}", "a".repeat(2040));
    set_source_url(&mut c, id, Some(format!("  {url}  "))).unwrap();
    assert_eq!(db::get_file(&c, id).unwrap().unwrap().source_url, Some(url));
    for url in [
        "https://a\nb",
        "http://a\u{7f}",
        "https://a\0b",
        "\nhttps://a",
        "https://a\t",
    ] {
        assert!(matches!(
            set_source_url(&mut c, id, Some(url.into())),
            Err(WriteError::Invalid { .. }
                | WriteError::Coded {
                    kind: crate::write::CodedKind::Invalid,
                    ..
                })
        ));
    }
}

#[test]
fn web_removes_legacy_long_tags_and_trashed_memberships() {
    let mut c = db::connect_in_memory().unwrap();
    let id = db::test_insert_minimal_file(&c, "/legacy", None).unwrap();
    let tag = "x".repeat(101);
    c.execute("INSERT INTO tags(name,color_hue) VALUES (?1,0)", [&tag])
        .unwrap();
    c.execute(
        "INSERT INTO file_tags(file_id,tag_id) VALUES (?1,last_insert_rowid())",
        [id],
    )
    .unwrap();
    assert_eq!(remove_tag(&mut c, id, &tag).unwrap().changes, 1);
    let cid = create_collection(&mut c, "legacy")
        .unwrap()
        .value
        .id
        .parse()
        .unwrap();
    add_files_to_collection(&mut c, cid, &[id]).unwrap();
    add_to_queue(&mut c, id).unwrap();
    c.execute("UPDATE files SET deleted_at='2026-10-16' WHERE id=?1", [id])
        .unwrap();
    assert_eq!(
        remove_file_from_collection(&mut c, cid, id)
            .unwrap()
            .changes,
        1
    );
    assert_eq!(remove_from_queue(&mut c, id).unwrap().changes, 1);
    assert!(db::list_collection_file_ids(&c, cid).unwrap().is_empty());
    assert!(c
        .query_row("SELECT queue_position FROM files WHERE id=?1", [id], |r| {
            r.get::<_, Option<i64>>(0)
        })
        .unwrap()
        .is_none());
}

#[test]
fn web_print_log_validates_timestamp_and_desktop_image_signatures() {
    use base64::Engine;
    let mut c = db::connect_in_memory().unwrap();
    let id = db::test_insert_minimal_file(&c, "/photo", None).unwrap();
    let too_long_date = format!("2026-10-16T00:00:00.{}Z", "0".repeat(44));
    assert_eq!(too_long_date.len(), 65);
    assert!(chrono::DateTime::parse_from_rfc3339(&too_long_date).is_ok());
    for date in [
        &too_long_date,
        "today",
        "2026-02-30T00:00:00Z",
        "2026-10-16",
        &"x".repeat(65),
    ] {
        assert!(matches!(
            add_print_log_entry(&mut c, id, date.into(), None, None),
            Err(WriteError::Invalid { .. }
                | WriteError::Coded {
                    kind: crate::write::CodedKind::Invalid,
                    ..
                })
        ));
    }
    for bytes in [&b"GIF89a"[..], b"<svg/>", b"", b"RIFF1234NOPE", b"\x89PNG"] {
        assert!(matches!(
            add_print_log_entry(
                &mut c,
                id,
                "2026-10-16T00:00:00.000Z".into(),
                None,
                Some(base64::engine::general_purpose::STANDARD.encode(bytes))
            ),
            Err(WriteError::Invalid { .. }
                | WriteError::Coded {
                    kind: crate::write::CodedKind::Invalid,
                    ..
                })
        ));
    }
    assert!(db::list_print_log_entries(&c, id).unwrap().is_empty());
    for bytes in [&b"\x89PNG\r\n\x1a\n"[..], b"\xff\xd8\xff", b"RIFF1234WEBP"] {
        add_print_log_entry(
            &mut c,
            id,
            "2026-10-16T02:00:00+02:00".into(),
            None,
            Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
        )
        .unwrap();
    }
    assert_eq!(db::list_print_log_entries(&c, id).unwrap().len(), 3);
}

#[test]
fn snapshot_limits_formats_and_rollback() {
    use base64::Engine;
    let mut c = db::connect_in_memory().unwrap();
    let id = db::test_insert_minimal_file(&c, "/snapshot.stl", None).unwrap();
    let encode = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    for bytes in [
        &b"\x89PNG\r\n\x1a\n"[..],
        &b"\xff\xd8\xff"[..],
        &b"RIFF0000WEBP"[..],
    ] {
        assert_eq!(
            set_render_snapshot(&mut c, id, &encode(bytes))
                .unwrap()
                .changes,
            1
        );
        assert_eq!(
            db::get_file(&c, id)
                .unwrap()
                .unwrap()
                .render_snapshot_png
                .as_deref(),
            Some(bytes)
        );
    }
    // Invalid Base64 beyond the encoded limit must fail at the length guard.
    let err = set_render_snapshot(
        &mut c,
        id,
        &"!".repeat(MAX_RENDER_SNAPSHOT_BASE64_BYTES + 1),
    )
    .unwrap_err();
    assert!(matches!(err, WriteError::Invalid { message } if message == "imageUploadTooLarge"));
    for input in [
        "!".into(),
        encode(b"GIF89a"),
        encode(&vec![0; MAX_CUSTOM_IMAGE_BYTES + 1]),
    ] {
        assert!(matches!(
            set_render_snapshot(&mut c, id, &input),
            Err(WriteError::Invalid { .. }
                | WriteError::Coded {
                    kind: crate::write::CodedKind::Invalid,
                    ..
                })
        ));
        assert_eq!(
            db::get_file(&c, id)
                .unwrap()
                .unwrap()
                .render_snapshot_png
                .as_deref(),
            Some(&b"RIFF0000WEBP"[..])
        );
        assert!(c.is_autocommit());
    }
    let mut max = vec![0; MAX_CUSTOM_IMAGE_BYTES];
    max[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    set_render_snapshot(&mut c, id, &encode(&max)).unwrap();
    assert_eq!(
        db::get_file(&c, id)
            .unwrap()
            .unwrap()
            .render_snapshot_png
            .unwrap(),
        max
    );
}

#[test]
fn custom_image_accepts_the_three_formats_and_rejects_everything_else() {
    use base64::Engine;
    let mut c = db::connect_in_memory().unwrap();
    let id = db::test_insert_minimal_file(&c, "/cover.stl", None).unwrap();
    let encode = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let stored = |c: &Connection| db::get_file(c, id).unwrap().unwrap().custom_image_png;
    for bytes in [
        &b"\x89PNG\r\n\x1a\n"[..],
        &b"\xff\xd8\xff"[..],
        &b"RIFF0000WEBP"[..],
    ] {
        assert_eq!(
            set_custom_image(&mut c, id, &encode(bytes))
                .unwrap()
                .changes,
            1
        );
        assert_eq!(stored(&c).as_deref(), Some(bytes));
    }
    let code = |r: WriteResult<Outcome<()>>| match r {
        Err(WriteError::Invalid { message }) => message,
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(
        code(set_custom_image(&mut c, id, "")),
        "imageUploadUnsupported"
    );
    assert_eq!(
        code(set_custom_image(&mut c, id, &encode(b"GIF89a"))),
        "imageUploadUnsupported"
    );
    assert_eq!(
        code(set_custom_image(&mut c, id, "!!")),
        "imageUploadUnreadable"
    );
    assert_eq!(
        code(set_custom_image(
            &mut c,
            id,
            &"!".repeat(MAX_RENDER_SNAPSHOT_BASE64_BYTES + 1)
        )),
        "imageUploadTooLarge"
    );
    assert_eq!(
        code(set_custom_image(
            &mut c,
            id,
            &encode(&vec![0; MAX_CUSTOM_IMAGE_BYTES + 1])
        )),
        "imageUploadTooLarge"
    );
    // Every rejection leaves the previous image untouched.
    assert_eq!(stored(&c).as_deref(), Some(&b"RIFF0000WEBP"[..]));
    assert!(c.is_autocommit());
    let mut max = vec![0; MAX_CUSTOM_IMAGE_BYTES];
    max[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    set_custom_image(&mut c, id, &encode(&max)).unwrap();
    assert_eq!(stored(&c).unwrap(), max);
    assert!(matches!(
        set_custom_image(&mut c, 999, &encode(b"\xff\xd8\xff")),
        Err(WriteError::NotFound { .. }
            | WriteError::Coded {
                kind: crate::write::CodedKind::NotFound,
                ..
            })
    ));
    // The render snapshot is a different column and must stay untouched.
    assert!(db::get_file(&c, id)
        .unwrap()
        .unwrap()
        .render_snapshot_png
        .is_none());
}

#[test]
fn web_auto_tagging_switch_defaults_on_and_only_writes_the_setting() {
    let mut c = db::connect_in_memory().unwrap();
    assert!(read::get_auto_tagging(&c).unwrap());
    let id = db::test_insert_minimal_file(&c, "/a.3mf", None).unwrap();
    add_tag(&mut c, id, "von-hand").unwrap();
    let blocked_before = db::blocked_tags::list_blocked_auto_tags(&c).unwrap();
    set_auto_tagging(&mut c, false).unwrap();
    assert!(!read::get_auto_tagging(&c).unwrap());
    // Only the value "0" means off, the same wire format the desktop writes.
    assert_eq!(
        db::printer_link::get_setting(&c, db::blocked_tags::SETTING_AUTO_TAGGING)
            .unwrap()
            .as_deref(),
        Some("0")
    );
    // Existing tags, manual tagging and the block list stay as they were.
    assert_eq!(
        db::get_file(&c, id).unwrap().unwrap().tags,
        vec!["von-hand".to_string()]
    );
    add_tag(&mut c, id, "noch-einer").unwrap();
    assert_eq!(
        db::blocked_tags::list_blocked_auto_tags(&c).unwrap(),
        blocked_before
    );
    set_auto_tagging(&mut c, true).unwrap();
    assert!(read::get_auto_tagging(&c).unwrap());
}

fn blocked(c: &Connection) -> Vec<String> {
    db::blocked_tags::list_blocked_auto_tags(c).unwrap()
}

#[test]
fn web_block_and_unblock_are_idempotent_and_count_only_real_changes() {
    let mut c = db::connect_in_memory().unwrap();
    // The stored name is the shared normalized form: case and language do not matter.
    assert_eq!(block_auto_tag(&mut c, "Multicolor").unwrap().changes, 1);
    assert_eq!(block_auto_tag(&mut c, " MEHRFARBIG ").unwrap().changes, 0);
    assert_eq!(blocked(&c), vec!["mehrfarbig"]);
    assert_eq!(unblock_auto_tag(&mut c, "multicolore").unwrap().changes, 1);
    assert_eq!(unblock_auto_tag(&mut c, "multicolore").unwrap().changes, 0);
    assert!(blocked(&c).is_empty());
}

#[test]
fn web_block_rejects_bad_names_and_the_list_cap_without_changing_anything() {
    let mut c = db::connect_in_memory().unwrap();
    for bad in ["", "   ", "a\nb", "a\u{7}", &"x".repeat(101)] {
        assert!(
            matches!(
                block_auto_tag(&mut c, bad),
                Err(WriteError::Invalid { .. }
                    | WriteError::Coded {
                        kind: crate::write::CodedKind::Invalid,
                        ..
                    })
            ),
            "{bad:?}"
        );
        assert!(
            matches!(
                unblock_auto_tag(&mut c, bad),
                Err(WriteError::Invalid { .. }
                    | WriteError::Coded {
                        kind: crate::write::CodedKind::Invalid,
                        ..
                    })
            ),
            "{bad:?}"
        );
    }
    assert!(blocked(&c).is_empty());
    block_auto_tag(&mut c, &"x".repeat(100)).unwrap();
    for i in 1..db::blocked_tags::MAX_BLOCKED_TAGS {
        block_auto_tag(&mut c, &format!("tag{i}")).unwrap();
    }
    assert_eq!(blocked(&c).len(), db::blocked_tags::MAX_BLOCKED_TAGS);
    assert!(matches!(
        block_auto_tag(&mut c, "one-too-many"),
        Err(WriteError::Invalid { .. }
            | WriteError::Coded {
                kind: crate::write::CodedKind::Invalid,
                ..
            })
    ));
    // Blocking a tag that is already on the full list still succeeds.
    assert_eq!(block_auto_tag(&mut c, "tag1").unwrap().changes, 0);
    assert_eq!(blocked(&c).len(), db::blocked_tags::MAX_BLOCKED_TAGS);
    // Lifting a block frees a slot.
    unblock_auto_tag(&mut c, "tag1").unwrap();
    block_auto_tag(&mut c, "one-too-many").unwrap();
}

/// Rejections name a registered code and carry only numbers as parameters.
#[test]
fn rejections_carry_codes_and_numbers_not_sentences() {
    use crate::error_code::ErrorCode;
    use crate::write::CodedKind;
    let mut c = db::connect_in_memory().unwrap();
    let id = db::test_insert_minimal_file(&c, "/a.3mf", None).unwrap();
    let coded = |e: WriteError| match e {
        WriteError::Coded { kind, code, params } => (kind, code, params),
        other => panic!("not coded: {other:?}"),
    };
    let (kind, code, params) = coded(add_tag(&mut c, id, " ").unwrap_err());
    assert_eq!(
        (kind, code, params),
        (CodedKind::Invalid, ErrorCode::TextEmpty, vec![])
    );
    let (_, code, params) = coded(add_tag(&mut c, id, &"x".repeat(101)).unwrap_err());
    assert_eq!(
        (code, params),
        (ErrorCode::TagNameTooLong, vec!["100".to_string()])
    );
    let (_, code, params) = coded(set_source_url(&mut c, id, Some("x".repeat(2049))).unwrap_err());
    assert_eq!(
        (code, params),
        (ErrorCode::TextTooLong, vec!["2048".to_string()])
    );
    let (_, code, params) = coded(set_license(&mut c, &vec![id; 501], None).unwrap_err());
    assert_eq!(
        (code, params),
        (ErrorCode::ReqIdsTooMany, vec!["500".to_string()])
    );
    let (_, code, _) = coded(set_license(&mut c, &[id], Some(&"x".repeat(201))).unwrap_err());
    assert_eq!(code, ErrorCode::LicenseInvalid);
    let (kind, code, _) = coded(set_favorite(&mut c, 999, true).unwrap_err());
    assert_eq!(
        (kind, code),
        (CodedKind::NotFound, ErrorCode::EntryNotFound)
    );
    let (kind, code, _) = coded(remove_files_from_catalog(&mut c, &[999]).unwrap_err());
    assert_eq!(
        (kind, code),
        (CodedKind::NotFound, ErrorCode::ModelNotFoundOrTrashed)
    );
    let (_, code, _) = coded(remove_files_from_catalog(&mut c, &[0]).unwrap_err());
    assert_eq!(code, ErrorCode::InvalidCatalogId);
}

#[test]
fn web_removing_files_keeps_their_bundle_membership_until_the_rows_are_dropped() {
    let mut c = db::connect_in_memory().unwrap();
    let ids: Vec<i64> = (0..3).map(|i| db::test_insert_minimal_file(&c, &format!("/r{i}.3mf"), None).unwrap()).collect();
    let bundle = db::bundles::create_bundle(&c, "Trio", db::bundles::BundleKind::Parts, &ids, "t").unwrap();
    // Removal only sends the models to the trash, so the bundle keeps all of them (like after "Move to trash").
    let removed = remove_files_from_catalog(&mut c, &ids).unwrap();
    assert_eq!(removed.value, 3);
    let members: i64 = c.query_row("SELECT COUNT(*) FROM bundle_members", [], |r| r.get(0)).unwrap();
    assert_eq!(members, 3);
    let deleted: i64 = c.query_row("SELECT COUNT(*) FROM files WHERE deleted_at IS NOT NULL AND trash_path IS NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(deleted, 3);
    // Dropping the rows (7-day clean-up / delete permanently) dissolves the bundle at the end.
    db::delete_file(&c, ids[0]).unwrap();
    assert!(db::bundles::get_bundle(&c, bundle).unwrap().is_some(), "two members are still a bundle");
    db::delete_file(&c, ids[1]).unwrap();
    db::delete_file(&c, ids[2]).unwrap();
    assert!(db::bundles::get_bundle(&c, bundle).unwrap().is_none());
    let rows: i64 = c
        .query_row("SELECT COUNT(*) FROM bundles", [], |r| r.get(0))
        .unwrap();
    let members: i64 = c
        .query_row("SELECT COUNT(*) FROM bundle_members", [], |r| r.get(0))
        .unwrap();
    assert_eq!((rows, members), (0, 0));
}

fn bundle_files(c: &Connection, n: usize) -> Vec<i64> {
    (0..n)
        .map(|i| db::test_insert_minimal_file(c, &format!("/bundle{i}.3mf"), None).unwrap())
        .collect()
}

#[test]
fn web_bundles_are_created_changed_and_dissolved_with_counted_changes() {
    let mut c = db::connect_in_memory().unwrap();
    let f = bundle_files(&c, 4);
    let created = create_bundle(&mut c, "Vase", "variants", &f[..2]).unwrap();
    assert_eq!(created.changes, 2);
    let id: i64 = created.value.id.parse().unwrap();
    assert_eq!(
        (created.value.name.as_str(), created.value.kind.as_str()),
        ("Vase", "variants")
    );
    assert_eq!(
        add_files_to_bundle(&mut c, id, &f[2..])
            .unwrap()
            .value
            .members
            .len(),
        4
    );
    assert_eq!(
        update_bundle(&mut c, id, Some("Vase 2"), None)
            .unwrap()
            .changes,
        1
    );
    assert_eq!(update_bundle(&mut c, id, None, None).unwrap().changes, 0);
    assert_eq!(
        update_bundle_member(&mut c, f[3], Some("Lid"), Some(true))
            .unwrap()
            .changes,
        2
    );
    assert_eq!(
        update_bundle_member(&mut c, f[3], None, None)
            .unwrap()
            .changes,
        0
    );
    let listed = db::bundles::get_bundle(&c, id).unwrap().unwrap();
    assert_eq!(listed.name, "Vase 2");
    assert_eq!(listed.members[0].file_id, f[3]);
    assert_eq!(
        remove_files_from_bundle(&mut c, &[f[0], f[1]])
            .unwrap()
            .changes,
        2
    );
    assert_eq!(
        remove_files_from_bundle(&mut c, &[f[0]]).unwrap().changes,
        0,
        "a file in no bundle is ignored"
    );
    assert_eq!(dissolve_bundle(&mut c, id).unwrap().changes, 1);
    assert!(db::bundles::get_bundle(&c, id).unwrap().is_none());
    let files: i64 = c
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .unwrap();
    assert_eq!(files, 4);
}

#[test]
fn web_restore_brings_back_trashed_members_and_counts_the_ones_left_out() {
    let mut c = db::connect_in_memory().unwrap();
    let f = bundle_files(&c, 4);
    db::soft_delete_file(&c, f[2], None, "now").unwrap();
    db::delete_file(&c, f[3]).unwrap();
    let labels = Some(vec![
        "a".to_string(),
        "Lid".to_string(),
        String::new(),
        "gone".to_string(),
    ]);
    let restored = create_bundle_with(&mut c, "Vase", "parts", &f, labels, true).unwrap();
    assert_eq!(restored.changes, 3, "three members came back");
    let members: Vec<_> = restored
        .value
        .members
        .iter()
        .map(|m| (m.file_id.as_str(), m.label.as_deref(), m.in_trash))
        .collect();
    let (a, b) = (f[0].to_string(), f[1].to_string());
    let trashed = f[2].to_string();
    assert_eq!(
        members,
        vec![
            (a.as_str(), Some("a"), false),
            (b.as_str(), Some("Lid"), false),
            (trashed.as_str(), None, true)
        ]
    );
    // A plain create still refuses a file in the trash.
    let again: Vec<i64> = (0..2)
        .map(|i| db::test_insert_minimal_file(&c, &format!("/again{i}.3mf"), None).unwrap())
        .collect();
    db::soft_delete_file(&c, again[0], None, "now").unwrap();
    assert!(create_bundle_with(&mut c, "X", "parts", &again, None, false).is_err());
    assert!(
        create_bundle_with(
            &mut c,
            "X",
            "parts",
            &again,
            Some(vec![String::new()]),
            true
        )
        .is_err(),
        "labels must match the files"
    );
}

#[test]
fn web_bundle_rejections_carry_codes_and_change_nothing() {
    use crate::error_code::ErrorCode;
    use crate::write::CodedKind;
    let mut c = db::connect_in_memory().unwrap();
    let f = bundle_files(&c, 3);
    let coded = |e: WriteError| match e {
        WriteError::Coded { kind, code, params } => (kind, code, params),
        other => panic!("not coded: {other:?}"),
    };
    let (kind, code, _) = coded(create_bundle(&mut c, "A", "other", &f).unwrap_err());
    assert_eq!(
        (kind, code),
        (CodedKind::Invalid, ErrorCode::BundleKindInvalid)
    );
    let (_, code, params) =
        coded(create_bundle(&mut c, "A", "parts", &vec![f[0]; 501]).unwrap_err());
    assert_eq!(
        (code, params),
        (ErrorCode::ReqIdsTooMany, vec!["500".to_string()])
    );
    let (_, code, params) =
        coded(create_bundle(&mut c, "A", "parts", &[f[0], f[1], 999]).unwrap_err());
    assert_eq!((code, params), (ErrorCode::EntryNotFound, vec![]));
    let (_, code, _) = coded(create_bundle(&mut c, "A", "parts", &[]).unwrap_err());
    assert_eq!(code, ErrorCode::BundleTooFewFiles);
    let (_, code, params) =
        coded(create_bundle(&mut c, &"n".repeat(121), "parts", &f).unwrap_err());
    assert_eq!(
        (code, params),
        (ErrorCode::BundleNameInvalid, vec!["120".to_string()])
    );
    let rows: i64 = c
        .query_row(
            "SELECT (SELECT COUNT(*) FROM bundles) + (SELECT COUNT(*) FROM bundle_members)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rows, 0, "no rejected call left a row behind");

    let id: i64 = create_bundle(&mut c, "A", "parts", &f[..2])
        .unwrap()
        .value
        .id
        .parse()
        .unwrap();
    for error in [
        update_bundle(&mut c, 999, Some("x"), None).unwrap_err(),
        add_files_to_bundle(&mut c, 999, &[f[2]]).unwrap_err(),
        dissolve_bundle(&mut c, 999).unwrap_err(),
    ] {
        let (kind, code, _) = coded(error);
        assert_eq!(
            (kind, code),
            (CodedKind::NotFound, ErrorCode::BundleNotFound)
        );
    }
    let (kind, code, _) = coded(update_bundle_member(&mut c, 999, None, None).unwrap_err());
    assert_eq!(
        (kind, code),
        (CodedKind::NotFound, ErrorCode::EntryNotFound)
    );
    let (kind, code, _) = coded(update_bundle_member(&mut c, f[2], Some("x"), None).unwrap_err());
    assert_eq!(
        (kind, code),
        (CodedKind::Invalid, ErrorCode::EntryNotFound),
        "a file in no bundle has no label"
    );
    let (_, code, params) =
        coded(update_bundle_member(&mut c, f[0], Some(&"l".repeat(61)), None).unwrap_err());
    assert_eq!(
        (code, params),
        (ErrorCode::BundleLabelInvalid, vec!["60".to_string()])
    );
    let (_, code, _) = coded(update_bundle(&mut c, id, None, Some("x")).unwrap_err());
    assert_eq!(code, ErrorCode::BundleKindInvalid);
}

#[test]
fn desktop_and_web_bundles_give_the_same_answer() {
    let mut web = db::connect_in_memory().unwrap();
    let desktop = db::connect_in_memory().unwrap();
    let wf = bundle_files(&web, 3);
    let df = bundle_files(&desktop, 3);
    let from_web = create_bundle(&mut web, "Vase", "parts", &wf).unwrap().value;
    let from_desktop = crate::write::create_bundle(
        &desktop,
        "Vase".into(),
        "parts".into(),
        df.iter().map(|id| id.to_string()).collect(),
    )
    .unwrap();
    let shape = |dto: &crate::read::BundleDto| {
        let mut value = serde_json::to_value(dto).unwrap();
        value["createdAt"] = serde_json::Value::Null;
        value
    };
    assert_eq!(shape(&from_web), shape(&from_desktop));
    assert_eq!(
        shape(&crate::read::list_bundles(&web).unwrap()[0]),
        shape(&crate::read::list_bundles(&desktop).unwrap()[0])
    );
}

#[test]
fn rename_tags_validate_and_preserve_assignments() {
    let mut c = db::connect_in_memory().unwrap();
    let id = db::test_insert_minimal_file(&c, "/tag.3mf", None).unwrap();
    add_tag(&mut c, id, "custom").unwrap();
    add_tag(&mut c, id, "existing").unwrap();
    for (name, code) in [
        (" ", ErrorCode::TagNameEmpty),
        ("custom", ErrorCode::TagNameUnchanged),
        ("existing", ErrorCode::TagNameExists),
    ] {
        assert!(
            matches!(rename_tag(&mut c, "custom", name), Err(WriteError::Coded { code: actual, .. }) if actual == code)
        );
    }
    assert!(rename_tag(&mut c, "missing", "new").is_err());
    assert!(rename_tag(&mut c, "custom", &"😀".repeat(51)).is_err());
    assert_eq!(rename_tag(&mut c, "custom", "Custom").unwrap().value, 1);
    assert_eq!(
        rename_tag(&mut c, "Custom", " MULTIPART ").unwrap().value,
        1
    );
    assert!(rename_tag(&mut c, "mehrteilig", "Multipart").is_err());
    let tags = db::get_file(&c, id).unwrap().unwrap().tags;
    assert!(tags.contains(&"mehrteilig".to_string()));
    assert!(!tags.contains(&"custom".to_string()));
}

#[test]
fn merge_tags_is_atomic_and_deduplicates_including_trash() {
    let mut c = db::connect_in_memory().unwrap();
    let a = db::test_insert_minimal_file(&c, "/a.3mf", None).unwrap();
    let b = db::test_insert_minimal_file(&c, "/b.3mf", None).unwrap();
    for id in [a, b] {
        add_tag(&mut c, id, "source").unwrap();
    }
    add_tag(&mut c, a, "target").unwrap();
    c.execute("UPDATE files SET deleted_at='2026-11-22' WHERE id=?1", [b])
        .unwrap();
    for (source, target) in [
        ("source", "source"),
        ("missing", "target"),
        ("source", "missing"),
    ] {
        assert!(merge_tags(&mut c, source, target).is_err());
    }
    c.execute_batch("CREATE TRIGGER reject_tag_delete BEFORE DELETE ON tags BEGIN SELECT RAISE(ABORT, 'test failure'); END;").unwrap();
    assert!(merge_tags(&mut c, "source", "target").is_err());
    assert_eq!(
        tag_model_count(&c, tag_id(&c, "target").unwrap()).unwrap(),
        1
    );
    assert_eq!(
        tag_model_count(&c, tag_id(&c, "source").unwrap()).unwrap(),
        2
    );
    c.execute_batch("DROP TRIGGER reject_tag_delete;").unwrap();
    assert_eq!(merge_tags(&mut c, "source", "target").unwrap().value, 2);
    assert!(tag_id(&c, "source").is_err());
    assert_eq!(
        tag_model_count(&c, tag_id(&c, "target").unwrap()).unwrap(),
        2
    );
}

fn limit_reached<T: std::fmt::Debug>(result: WriteResult<T>, max: i64) {
    match result {
        Err(WriteError::Coded {
            code: ErrorCode::WebLimitReached,
            params,
            ..
        }) => assert_eq!(params, vec![max.to_string()]),
        other => panic!("expected WebLimitReached({max}), got {other:?}"),
    }
}
fn count_rows(c: &Connection, table: &str) -> i64 {
    c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn tag_quota_per_catalog_refuses_a_new_tag_but_not_a_known_one() {
    let mut c = db::connect_in_memory().unwrap();
    let a = db::test_insert_minimal_file(&c, "/a.3mf", None).unwrap();
    let b = db::test_insert_minimal_file(&c, "/b.3mf", None).unwrap();
    add_tag(&mut c, a, "known").unwrap();
    c.execute_batch(&format!(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < {}) INSERT INTO tags(name,color_hue) SELECT 'bulk' || i, 0 FROM n",
        MAX_TAGS - count_rows(&c, "tags")
    ))
    .unwrap();
    assert_eq!(count_rows(&c, "tags"), MAX_TAGS);
    // A new tag would be number MAX_TAGS + 1: refused, nothing written.
    limit_reached(add_tag(&mut c, b, "brand-new"), MAX_TAGS);
    assert_eq!(count_rows(&c, "tags"), MAX_TAGS);
    // Gegenprobe: a tag that already exists is still attachable (it creates no new tag) and
    // adding it again to the same file stays a harmless no-op.
    add_tag(&mut c, b, "known").unwrap();
    add_tag(&mut c, b, "known").unwrap();
    assert_eq!(count_rows(&c, "tags"), MAX_TAGS);
    // Gegenprobe: freeing one place lets a new tag in.
    c.execute("DELETE FROM tags WHERE name='bulk1'", [])
        .unwrap();
    add_tag(&mut c, b, "brand-new").unwrap();
}

#[test]
fn tag_quota_per_file_refuses_the_next_tag_but_not_a_repeat() {
    let mut c = db::connect_in_memory().unwrap();
    let a = db::test_insert_minimal_file(&c, "/a.3mf", None).unwrap();
    let b = db::test_insert_minimal_file(&c, "/b.3mf", None).unwrap();
    for n in 0..MAX_TAGS_PER_FILE {
        add_tag(&mut c, a, &format!("t{n}")).unwrap();
    }
    limit_reached(add_tag(&mut c, a, "one-too-many"), MAX_TAGS_PER_FILE);
    assert_eq!(count_rows(&c, "file_tags"), MAX_TAGS_PER_FILE);
    // Gegenprobe: a tag the file already has is not refused, and another file is not affected.
    add_tag(&mut c, a, "t0").unwrap();
    add_tag(&mut c, b, "one-too-many").unwrap();
    remove_tag(&mut c, a, "t1").unwrap();
    add_tag(&mut c, a, "now-fits").unwrap();
}

#[test]
fn collection_quota_refuses_the_next_collection_until_one_is_deleted() {
    let mut c = db::connect_in_memory().unwrap();
    c.execute_batch(&format!(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < {MAX_COLLECTIONS}) INSERT INTO collections(name, created_at) SELECT 'c' || i, '2026-01-01T00:00:00Z' FROM n"
    ))
    .unwrap();
    limit_reached(create_collection(&mut c, "too many"), MAX_COLLECTIONS);
    assert_eq!(count_rows(&c, "collections"), MAX_COLLECTIONS);
    // Gegenprobe: renaming is not creating, and deleting one frees exactly one place.
    rename_collection(&mut c, 1, "renamed").unwrap();
    delete_collection(&mut c, 2).unwrap();
    create_collection(&mut c, "fits again").unwrap();
    limit_reached(create_collection(&mut c, "full again"), MAX_COLLECTIONS);
}

#[test]
fn collection_file_quota_counts_only_models_that_are_not_members_yet() {
    let mut c = db::connect_in_memory().unwrap();
    let cid: i64 = create_collection(&mut c, "big")
        .unwrap()
        .value
        .id
        .parse()
        .unwrap();
    let mut files = Vec::new();
    for n in 0..=MAX_COLLECTION_FILES {
        files.push(db::test_insert_minimal_file(&c, &format!("/f{n}.3mf"), None).unwrap());
    }
    let (full, extra) = files.split_at(MAX_COLLECTION_FILES as usize);
    c.execute_batch(&format!(
        "INSERT INTO collection_files(collection_id,file_id,position) SELECT {cid}, id, id FROM files WHERE id <= {}",
        full[full.len() - 1]
    ))
    .unwrap();
    assert_eq!(count_rows(&c, "collection_files"), MAX_COLLECTION_FILES);
    limit_reached(
        add_files_to_collection(&mut c, cid, &[extra[0]]),
        MAX_COLLECTION_FILES,
    );
    assert_eq!(count_rows(&c, "collection_files"), MAX_COLLECTION_FILES);
    // Gegenprobe: a model that is already in the collection is no new member.
    add_files_to_collection(&mut c, cid, &[full[0], full[0]]).unwrap();
    assert_eq!(count_rows(&c, "collection_files"), MAX_COLLECTION_FILES);
    // Gegenprobe: a batch counts its new models once and a freed place is usable.
    remove_file_from_collection(&mut c, cid, full[0]).unwrap();
    limit_reached(
        add_files_to_collection(&mut c, cid, &[extra[0], full[0]]),
        MAX_COLLECTION_FILES,
    );
    add_files_to_collection(&mut c, cid, &[extra[0], extra[0]]).unwrap();
    assert_eq!(count_rows(&c, "collection_files"), MAX_COLLECTION_FILES);
}

#[test]
fn web_creator_is_cleaned_bounded_and_atomic() {
    let mut c = db::connect_in_memory().unwrap();
    let a = db::test_insert_minimal_file(&c, "/a.3mf", None).unwrap();
    let b = db::test_insert_minimal_file(&c, "/b.3mf", None).unwrap();
    let creator = |c: &Connection, id| db::get_file(c, id).unwrap().unwrap().creator;
    assert_eq!(set_creator(&mut c, &[a, b, a], Some("  Jane\n Doe ")).unwrap().changes, 3);
    assert_eq!(creator(&c, a).as_deref(), Some("Jane Doe"));
    assert_eq!(creator(&c, b).as_deref(), Some("Jane Doe"));
    // A missing model, a text that is too long or too many ids change nothing.
    assert!(matches!(
        set_creator(&mut c, &[a, 999], Some("Max")),
        Err(WriteError::NotFound { .. } | WriteError::Coded { kind: crate::write::CodedKind::NotFound, .. })
    ));
    let too_long = set_creator(&mut c, &[a], Some(&"x".repeat(201))).unwrap_err();
    assert!(matches!(too_long, WriteError::Coded { code: ErrorCode::TextTooLong, ref params, .. } if params == &["200".to_string()]));
    assert!(matches!(
        set_creator(&mut c, &vec![a; 501], None),
        Err(WriteError::Coded { code: ErrorCode::ReqIdsTooMany, .. })
    ));
    assert_eq!(creator(&c, a).as_deref(), Some("Jane Doe"));
    // 500 is allowed, an empty value clears.
    set_creator(&mut c, &vec![a; 500], Some("")).unwrap();
    assert_eq!(creator(&c, a), None);
    assert_eq!(creator(&c, b).as_deref(), Some("Jane Doe"));
}

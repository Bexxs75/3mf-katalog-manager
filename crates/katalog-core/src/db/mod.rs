pub mod instance_lock;
pub use repository::{
    invalidate_old_render_snapshots, refresh_render_lighting, RENDER_LIGHTING_VERSION,
};
pub mod bundles;
mod collections;
pub mod error;
pub mod creators;
mod folder_subtree;
pub mod licenses;
pub mod models;
mod repository;
mod tag_fragments;
pub use folder_subtree::{folder_subtree_ids, FOLDER_SUBTREE_CTE};
pub mod blocked_tags;
pub mod companions;
pub mod known_copies;
pub mod sources;
pub use tag_fragments::cleanup_tag_fragments;
pub mod printers;
// Printer connection: settings, connections, fetched prints.
pub mod print_technology;
pub mod printer_link;
pub mod slicer_reports;
pub mod model_picker;
pub mod settings_window;
pub mod thingiverse;
pub use thingiverse::scrub_secrets;
mod migrations;
pub mod server_start;

pub use migrations::run_migrations;
// Used by the desktop backup tests.
#[cfg(feature = "test-support")]
pub use migrations::{
    BLOCKED_AUTO_TAGS_MIGRATION_VERSION, SOURCE_COLUMNS_MIGRATION_VERSION,
    SPOOL_COLOR_LIST_MIGRATION_VERSION,
};

/// Schema version of this build (update notice and tests that check the migration backup).
pub fn migrations_current_version() -> i64 {
    migrations::CURRENT_SCHEMA_VERSION
}

pub(crate) use repository::FolderPaths;
pub use repository::{repair_missing_folders, set_auto_tag_limit};
pub use repository::{
    add_tag_to_file, attach_folder_to_parent_by_path, connect, connect_with_report,
    delete_filament_spool, delete_file, delete_print_log_entry, delete_unused_tags,
    ensure_folder_path, find_existing_by_hash, find_existing_by_path, folder_path_exists,
    get_filament_spool, get_file, get_registered_slicer, insert_filament_spool,
    insert_file_within_tx, insert_folder_with_parent, insert_print_log_entry,
    insert_registered_slicer, list_all_file_tags, list_filament_spools,
    list_filament_spools_with_images, list_file_images, list_file_summaries, list_files,
    list_files_by_ids, list_folders, list_issue_rows, list_print_log_entries,
    list_registered_slicers, list_tag_counts, list_trash, mark_file_viewed, max_queue_position,
    merge_tags, open_read_only, open_read_write, purge_expired_trash, remove_tag_from_file,
    rename_file, rename_folder_name, rename_tag, restore_file, set_custom_image_png, set_favorite,
    set_folder_parent, set_print_status, set_queue_position, set_render_snapshot_png,
    set_source_url, soft_delete_file, update_filament_spool, update_file_folder,
    update_paths_under_folder, update_scanned_metadata, ExistingFileRef, FileImages, FileSummary,
    IssueRow, MigrationReport,
};
pub use repository::{
    list_filament_spools_with_image_flags, update_filament_spool_image_policy, BACKUP_DIR_NAME,
};
#[cfg(any(test, feature = "test-support"))]
pub use repository::{list_files_missing_content_hash, set_content_hash};

#[cfg(any(test, feature = "test-support"))]
pub use repository::insert_folder;

// Only used in tests outside the DB layer.
#[cfg(any(test, feature = "test-support"))]
pub use repository::insert_file;

#[cfg(any(test, feature = "test-support"))]
pub use repository::test_insert_minimal_file;

// Only used internally by repository::init() in production.
#[cfg(any(test, feature = "test-support"))]
pub use repository::merge_auto_tag_aliases;

pub use collections::{
    add_file_to_collection, create_collection, delete_collection, list_collection_file_ids,
    list_collections, list_collections_of_file, max_collection_position,
    remove_file_from_collection, rename_collection, set_collection_position,
};

#[cfg(any(test, feature = "test-support"))]
pub use repository::connect_in_memory;

#[cfg(any(test, feature = "test-support"))]
pub use repository::SCHEMA_SQL;

#[cfg(any(test, feature = "test-support"))]
pub use repository::{file_exists_by_hash, file_exists_by_path};
#[cfg(any(test, feature = "test-support"))]
pub use repository::{max_folder_id, remove_new_folder_rows};

#[cfg(test)]
mod auto_tag_tests;
#[cfg(test)]
pub(crate) mod print_info_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use models::{FileType, MaterialRecord, NewFilamentSpool, NewFile, NewPrintLogEntry};
    use std::collections::BTreeMap;

    #[test]
    fn insert_drops_blocked_tags_but_keeps_the_others() {
        let mut conn = connect_in_memory().expect("connect");
        blocked_tags::block_auto_tag(&conn, "miniatur").unwrap();
        let mut file = sample_file();
        file.tags = vec!["Miniature".into(), "miniatur".into(), "kabelhalter".into()];
        let id = insert_file(&mut conn, &file).expect("insert");
        let tags: Vec<String> = list_all_file_tags(&conn)
            .unwrap()
            .into_iter()
            .filter(|(f, _)| *f == id)
            .map(|(_, t)| t)
            .collect();
        assert_eq!(tags, vec!["kabelhalter".to_string()]);
    }

    #[test]
    fn auto_tagging_is_on_by_default_and_insert_assigns_tags() {
        let mut conn = connect_in_memory().expect("connect");
        assert!(blocked_tags::auto_tagging_enabled(&conn).unwrap());
        let mut file = sample_file();
        file.tags = vec!["kabelhalter".into()];
        let id = insert_file(&mut conn, &file).expect("insert");
        assert_eq!(tags_of(&conn, id), vec!["kabelhalter".to_string()]);
    }

    #[test]
    fn insert_assigns_no_tags_while_auto_tagging_is_off_and_keeps_existing_ones() {
        let mut conn = connect_in_memory().expect("connect");
        let mut file = sample_file();
        file.tags = vec!["kabelhalter".into()];
        let before = insert_file(&mut conn, &file).expect("insert");
        blocked_tags::set_auto_tagging_enabled(&conn, false).unwrap();
        assert!(!blocked_tags::auto_tagging_enabled(&conn).unwrap());
        file.path = "/tmp/other.3mf".into();
        let after = insert_file(&mut conn, &file).expect("insert");
        assert_eq!(
            tags_of(&conn, before),
            vec!["kabelhalter".to_string()],
            "existing tags stay"
        );
        assert!(tags_of(&conn, after).is_empty());
        // Manual assignment and the block list keep working while the switch is off.
        add_tag_to_file(&conn, after, "von-hand").unwrap();
        blocked_tags::block_auto_tag(&conn, "miniatur").unwrap();
        assert_eq!(tags_of(&conn, after), vec!["von-hand".to_string()]);
        blocked_tags::set_auto_tagging_enabled(&conn, true).unwrap();
        file.path = "/tmp/third.3mf".into();
        let third = insert_file(&mut conn, &file).expect("insert");
        assert_eq!(tags_of(&conn, third), vec!["kabelhalter".to_string()]);
    }

    fn sample_file() -> NewFile {
        let mut metadata = BTreeMap::new();
        metadata.insert("Designer".to_string(), "Jane".to_string());

        NewFile {
            name: "cube.3mf".to_string(),
            path: "/tmp/cube.3mf".to_string(),
            file_type: FileType::ThreeMf,
            folder_id: None,
            origin: "local".to_string(),
            cloud_id: None,
            sync_status: "local-only".to_string(),
            file_size_bytes: 1024,
            dimensions_mm: Some([10.0, 10.0, 10.0]),
            volume_cm3: Some(1.0),
            object_count: Some(1),
            thumbnail_png: None,
            imported_at: "2026-09-08T12:00:00Z".to_string(),
            file_modified_at: None,
            materials: vec![MaterialRecord {
                name: "PLA".to_string(),
                display_color: Some("#ff0000".to_string()),
            }],
            metadata,
            tags: vec!["cube".to_string(), "test".to_string()],
            print_status: "not_printed".to_string(),
            last_viewed_at: None,
            creator: None,
            content_hash: None,
            render_snapshot_png: None,
            custom_image_png: None,
            source_url: None,
            license: None,
            source: Default::default(),
            queue_position: None,
            favorite: false,
            plate_count: None,
            plate_dimensions_json: None,
            slice_info_json: None,
            print_info: None,
        }
    }

    #[test]
    fn stores_and_lists_the_new_file_columns() {
        let mut conn = connect_in_memory().expect("connect");
        let mut file = sample_file();
        file.print_status = "printed".to_string();
        file.creator = Some("Jane".to_string());
        file.content_hash = Some("abc123".to_string());
        let id = insert_file(&mut conn, &file).expect("insert");

        let stored = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(stored.print_status, "printed");
        assert_eq!(stored.last_viewed_at, None);
        assert_eq!(stored.creator, Some("Jane".to_string()));
        assert_eq!(stored.content_hash, Some("abc123".to_string()));
    }

    #[test]
    fn plate_dimensions_roundtrip_in_full_and_summary_reads() {
        let mut conn = connect_in_memory().unwrap();
        let mut file = sample_file();
        file.plate_dimensions_json =
            Some(r#"[{"number":1,"name":"lithophane","dimensionsMm":[144,108,2.5]}]"#.into());
        let id = insert_file(&mut conn, &file).unwrap();
        let fetched = get_file(&conn, id).unwrap().unwrap();
        assert_eq!(fetched.plate_dimensions_json, file.plate_dimensions_json);
        let summaries = list_file_summaries(&conn).unwrap();
        assert_eq!(
            summaries[0].plate_dimensions_json,
            file.plate_dimensions_json
        );
        let dto = crate::read::summary_to_dto(summaries.into_iter().next().unwrap());
        assert_eq!(
            dto.plate_dimensions.unwrap()[0].dimensions_mm,
            [144.0, 108.0, 2.5]
        );
        let mut legacy = sample_file();
        legacy.path = "/tmp/legacy.3mf".into();
        let id = insert_file(&mut conn, &legacy).unwrap();
        assert!(get_file(&conn, id)
            .unwrap()
            .unwrap()
            .plate_dimensions_json
            .is_none());
    }

    #[test]
    fn insert_and_get_file_roundtrips_plate_count() {
        let mut conn = connect_in_memory().expect("connect");
        let mut file = sample_file();
        file.plate_count = Some(2);
        let id = insert_file(&mut conn, &file).expect("insert");
        let fetched = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(fetched.plate_count, Some(2));
    }

    #[test]
    fn insert_and_get_file_roundtrips_slice_info_json() {
        let mut conn = connect_in_memory().expect("connect");
        let mut file = sample_file();
        file.slice_info_json = Some(r#"{"total_weight_g":12.4,"plates":[]}"#.to_string());
        let id = insert_file(&mut conn, &file).expect("insert");
        let fetched = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(
            fetched.slice_info_json,
            Some(r#"{"total_weight_g":12.4,"plates":[]}"#.to_string())
        );
    }

    #[test]
    fn set_print_status_updates_the_status() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        set_print_status(&conn, id, "printed").expect("update");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(file.print_status, "printed");
    }

    #[test]
    fn set_favorite_toggles_the_flag() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        let before = get_file(&conn, id).expect("query").expect("present");
        assert!(!before.favorite);

        set_favorite(&conn, id, true).expect("set favorite");
        let after = get_file(&conn, id).expect("query").expect("present");
        assert!(after.favorite);

        set_favorite(&conn, id, false).expect("unset favorite");
        let reverted = get_file(&conn, id).expect("query").expect("present");
        assert!(!reverted.favorite);
    }

    #[test]
    fn mark_file_viewed_sets_a_timestamp() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");
        let before = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(before.last_viewed_at, None);

        mark_file_viewed(&conn, id).expect("mark viewed");
        let after = get_file(&conn, id).expect("query").expect("present");
        assert!(after.last_viewed_at.is_some());
    }

    #[test]
    fn file_exists_by_hash_finds_only_matching_hash() {
        let mut conn = connect_in_memory().expect("connect");
        let mut file = sample_file();
        file.content_hash = Some("hash-a".to_string());
        insert_file(&mut conn, &file).expect("insert");

        assert!(file_exists_by_hash(&conn, "hash-a").expect("query"));
        assert!(!file_exists_by_hash(&conn, "hash-b").expect("query"));
    }

    #[test]
    fn find_existing_returns_id_and_name_of_live_matches_only() {
        let mut conn = connect_in_memory().expect("connect");
        let mut file = sample_file();
        file.content_hash = Some("hash-a".to_string());
        let id = insert_file(&mut conn, &file).expect("insert");

        let by_hash = find_existing_by_hash(&conn, "hash-a").expect("query");
        assert_eq!(
            by_hash,
            vec![ExistingFileRef {
                id,
                name: "cube.3mf".into()
            }]
        );
        let by_path = find_existing_by_path(&conn, "/tmp/cube.3mf").expect("query");
        assert_eq!(by_path, by_hash);
        assert!(find_existing_by_hash(&conn, "hash-b")
            .expect("query")
            .is_empty());
        assert!(find_existing_by_path(&conn, "/tmp/other.3mf")
            .expect("query")
            .is_empty());

        conn.execute(
            "UPDATE files SET deleted_at = '2026-01-01T00:00:00Z' WHERE id = ?1",
            [id],
        )
        .unwrap();
        assert!(find_existing_by_hash(&conn, "hash-a")
            .expect("query")
            .is_empty());
        assert!(find_existing_by_path(&conn, "/tmp/cube.3mf")
            .expect("query")
            .is_empty());
    }

    #[test]
    fn find_existing_by_hash_reports_every_match_up_to_two() {
        let mut conn = connect_in_memory().expect("connect");
        for (name, path) in [
            ("a.3mf", "/tmp/a.3mf"),
            ("a(2).3mf", "/tmp/a(2).3mf"),
            ("a(3).3mf", "/tmp/a(3).3mf"),
        ] {
            let mut file = sample_file();
            file.name = name.into();
            file.path = path.into();
            file.content_hash = Some("same".into());
            insert_file(&mut conn, &file).expect("insert");
        }
        let found = find_existing_by_hash(&conn, "same").expect("query");
        assert_eq!(found.len(), 2, "callers only need to tell one from several");
        let entry = crate::import::DuplicateEntry::new("/x/a.3mf".into(), "hash", &found);
        assert_eq!(
            entry.existing_file_name, None,
            "an ambiguous match must not be named"
        );
        assert_eq!(entry.existing_file_id, None);
        let single = crate::import::DuplicateEntry::new("/x/a.3mf".into(), "hash", &found[..1]);
        assert_eq!(single.existing_file_name.as_deref(), Some("a.3mf"));
        assert_eq!(single.existing_file_id, Some(found[0].id.to_string()));
    }

    #[test]
    fn inserts_and_reads_back_a_file() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        let file = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(file.name, "cube.3mf");
        assert_eq!(file.file_type, FileType::ThreeMf);
        assert_eq!(file.origin, "local");
        assert_eq!(file.sync_status, "local-only");
        assert_eq!(file.dimensions_mm, Some([10.0, 10.0, 10.0]));
        assert_eq!(file.materials.len(), 1);
        assert_eq!(file.materials[0].name, "PLA");
        assert_eq!(file.metadata.get("Designer"), Some(&"Jane".to_string()));
        assert_eq!(file.tags, vec!["cube".to_string(), "test".to_string()]);
    }

    #[test]
    fn list_files_returns_all_inserted_files() {
        let mut conn = connect_in_memory().expect("connect");
        insert_file(&mut conn, &sample_file()).expect("insert 1");

        let mut second = sample_file();
        second.name = "bracket.stl".to_string();
        second.path = "/tmp/bracket.stl".to_string();
        second.file_type = FileType::Stl;
        second.tags = vec![];
        insert_file(&mut conn, &second).expect("insert 2");

        let files = list_files(&conn).expect("list");
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].name, "bracket.stl");
        assert_eq!(files[1].name, "cube.3mf");
    }

    #[test]
    fn get_file_returns_none_for_missing_id() {
        let conn = connect_in_memory().expect("connect");
        assert!(get_file(&conn, 999).expect("query").is_none());
    }

    #[test]
    fn folders_round_trip() {
        let conn = connect_in_memory().expect("connect");
        insert_folder(&conn, "Miniatures").expect("insert folder");
        insert_folder(&conn, "Vases").expect("insert folder");

        let folders = list_folders(&conn).expect("list folders");
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[0].name, "Miniatures");
        assert_eq!(folders[1].name, "Vases");
    }

    #[test]
    fn tag_counts_and_deterministic_hue() {
        let mut conn = connect_in_memory().expect("connect");
        insert_file(&mut conn, &sample_file()).expect("insert");

        let counts = list_tag_counts(&conn).expect("tag counts");
        assert_eq!(counts.len(), 2);
        let cube_tag = counts.iter().find(|t| t.name == "cube").expect("cube tag");
        assert_eq!(cube_tag.count, 1);

        // Re-inserting a file with the same tag must reuse the tag row and
        // keep its color_hue stable rather than assigning a new one.
        let mut second = sample_file();
        second.name = "cube2.3mf".to_string();
        second.path = "/tmp/cube2.3mf".to_string();
        insert_file(&mut conn, &second).expect("insert 2");

        let counts_after = list_tag_counts(&conn).expect("tag counts after");
        let cube_tag_after = counts_after
            .iter()
            .find(|t| t.name == "cube")
            .expect("cube tag after");
        assert_eq!(cube_tag_after.count, 2);
        assert_eq!(cube_tag_after.color_hue, cube_tag.color_hue);
    }

    #[test]
    fn file_exists_by_path_reflects_current_db_state() {
        let mut conn = connect_in_memory().expect("connect");
        assert!(!file_exists_by_path(&conn, "/tmp/cube.3mf").expect("check"));

        insert_file(&mut conn, &sample_file()).expect("insert");
        assert!(file_exists_by_path(&conn, "/tmp/cube.3mf").expect("check"));
        assert!(!file_exists_by_path(&conn, "/tmp/other.3mf").expect("check"));
    }

    #[test]
    fn deletes_a_file_and_cascades_tags() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        delete_file(&conn, id).expect("delete");

        assert!(get_file(&conn, id).expect("query").is_none());
        let counts = list_tag_counts(&conn).expect("tag counts");
        assert!(counts.iter().all(|t| t.count == 0));
    }

    #[test]
    fn adds_and_removes_tags_on_a_file() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        add_tag_to_file(&conn, id, "neu-hinzugefuegt").expect("add tag");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert!(file.tags.contains(&"neu-hinzugefuegt".to_string()));

        remove_tag_from_file(&conn, id, "cube").expect("remove tag");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert!(!file.tags.contains(&"cube".to_string()));
        assert!(file.tags.contains(&"neu-hinzugefuegt".to_string()));
    }

    #[test]
    fn removing_the_last_use_of_a_tag_deletes_it() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        // "cube" is only attached to this one file (see sample_file()).
        remove_tag_from_file(&conn, id, "cube").expect("remove tag");

        let tags = list_tag_counts(&conn).expect("list tags");
        assert!(!tags.iter().any(|t| t.name == "cube"));
    }

    #[test]
    fn deleting_a_file_deletes_its_now_unused_tags() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        delete_file(&conn, id).expect("delete file");

        let tags = list_tag_counts(&conn).expect("list tags");
        assert!(!tags.iter().any(|t| t.name == "cube" || t.name == "test"));
    }

    #[test]
    fn deleting_a_file_keeps_tags_still_used_elsewhere() {
        let mut conn = connect_in_memory().expect("connect");
        let id_a = insert_file(&mut conn, &sample_file()).expect("insert a");
        let mut other = sample_file();
        other.name = "other.3mf".to_string();
        other.path = "/tmp/other.3mf".to_string();
        let _id_b = insert_file(&mut conn, &other).expect("insert b");

        delete_file(&conn, id_a).expect("delete file a");

        // "cube"/"test" are still attached to the second file and must not be deleted.
        let tags = list_tag_counts(&conn).expect("list tags");
        assert!(tags.iter().any(|t| t.name == "cube"));
        assert!(tags.iter().any(|t| t.name == "test"));
    }

    #[test]
    fn delete_unused_tags_removes_orphans_but_keeps_used_tags() {
        let mut conn = connect_in_memory().expect("connect");
        insert_file(&mut conn, &sample_file()).expect("insert");
        // Simulate an orphaned tag as earlier versions could leave behind.
        conn.execute(
            "INSERT INTO tags (name, color_hue) VALUES ('verwaist', 10)",
            [],
        )
        .expect("insert orphan tag");

        let removed = delete_unused_tags(&conn).expect("cleanup");
        assert_eq!(removed, 1);

        let tags = list_tag_counts(&conn).expect("list tags");
        assert!(!tags.iter().any(|t| t.name == "verwaist"));
        assert!(tags.iter().any(|t| t.name == "cube"));
    }

    fn sample_filament_spool() -> NewFilamentSpool {
        NewFilamentSpool {
            nozzle_temp_min: None,
            nozzle_temp_max: None,
            bed_temp_min: None,
            bed_temp_max: None,
            print_speed_min: None,
            print_speed_max: None,
            material: "PLA".to_string(),
            manufacturer: Some("Bambu Lab".to_string()),
            color: Some("Schwarz".to_string()),
            location: Some("Regal A · Fach 1".to_string()),
            diameter_mm: 1.75,
            original_weight_g: 1000.0,
            remaining_weight_g: 620.0,
            price: Some(19.99),
            image_png: None,
            color_hex: Some("#1a1a1a".to_string()),
            color_hexes: Vec::new(),
            kind: "filament".to_string(),
        }
    }

    #[test]
    fn inserts_and_lists_a_filament_spool() {
        let conn = connect_in_memory().expect("connect");
        insert_filament_spool(&conn, &sample_filament_spool()).expect("insert");

        let spools = list_filament_spools(&conn).expect("list");
        assert_eq!(spools.len(), 1);
        assert_eq!(spools[0].material, "PLA");
        assert_eq!(spools[0].manufacturer, Some("Bambu Lab".to_string()));
        assert_eq!(spools[0].color, Some("Schwarz".to_string()));
        assert_eq!(spools[0].diameter_mm, 1.75);
        assert_eq!(spools[0].original_weight_g, 1000.0);
        assert_eq!(spools[0].remaining_weight_g, 620.0);
        assert_eq!(spools[0].price, Some(19.99));
    }

    #[test]
    fn updates_a_filament_spool() {
        let conn = connect_in_memory().expect("connect");
        let id = insert_filament_spool(&conn, &sample_filament_spool()).expect("insert");

        let mut updated = sample_filament_spool();
        updated.remaining_weight_g = 450.0;
        updated.color = None;
        update_filament_spool(&conn, id, &updated).expect("update");

        let spools = list_filament_spools(&conn).expect("list");
        assert_eq!(spools.len(), 1);
        assert_eq!(spools[0].remaining_weight_g, 450.0);
        assert_eq!(spools[0].color, None);
    }

    #[test]
    fn deletes_a_filament_spool() {
        let conn = connect_in_memory().expect("connect");
        let id = insert_filament_spool(&conn, &sample_filament_spool()).expect("insert");

        delete_filament_spool(&conn, id).expect("delete");

        let spools = list_filament_spools(&conn).expect("list");
        assert!(spools.is_empty());
    }

    #[test]
    fn spool_weights_keep_one_decimal() {
        let conn = crate::db::connect_in_memory().unwrap();
        conn.execute(
            "INSERT INTO filament_spools (material, diameter_mm, original_weight_g, remaining_weight_g, created_at)
             VALUES ('PLA', 1.75, 1000, 612.4, '2026-09-24')",
            [],
        )
        .unwrap();
        let spools = crate::db::list_filament_spools(&conn).unwrap();
        assert_eq!(spools[0].remaining_weight_g, 612.4);
        assert_eq!(spools[0].original_weight_g, 1000.0);
    }

    #[test]
    fn integer_weights_from_old_databases_read_as_f64() {
        let conn = crate::db::connect_in_memory().unwrap();
        conn.execute(
            "INSERT INTO filament_spools (material, diameter_mm, original_weight_g, remaining_weight_g, created_at)
             VALUES ('PLA', 1.75, 1000, 600, '2026-09-24')",
            [],
        )
        .unwrap();
        let spools = crate::db::list_filament_spools(&conn).unwrap();
        assert_eq!(spools[0].remaining_weight_g, 600.0);
    }

    #[test]
    fn stores_and_lists_a_filament_spool_image() {
        let conn = connect_in_memory().expect("connect");
        let mut with_image = sample_filament_spool();
        with_image.image_png = Some(vec![137, 80, 78, 71]); // PNG magic bytes as placeholder data
        insert_filament_spool(&conn, &with_image).expect("insert");

        let spools = list_filament_spools(&conn).expect("list");
        assert_eq!(spools.len(), 1);
        assert_eq!(spools[0].image_png, Some(vec![137, 80, 78, 71]));
    }

    #[test]
    fn list_files_missing_content_hash_returns_only_files_without_a_hash() {
        let mut conn = connect_in_memory().expect("connect");

        let mut without_hash = sample_file();
        without_hash.content_hash = None;
        let id_without = insert_file(&mut conn, &without_hash).expect("insert without hash");

        let mut with_hash = sample_file();
        with_hash.name = "hashed.3mf".to_string();
        with_hash.path = "/tmp/hashed.3mf".to_string();
        with_hash.content_hash = Some("already-hashed".to_string());
        insert_file(&mut conn, &with_hash).expect("insert with hash");

        let missing = list_files_missing_content_hash(&conn).expect("list missing");
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].0, id_without);
        assert_eq!(missing[0].1, "/tmp/cube.3mf");
    }

    #[test]
    fn set_content_hash_stores_the_hash() {
        let mut conn = connect_in_memory().expect("connect");
        let mut file = sample_file();
        file.content_hash = None;
        let id = insert_file(&mut conn, &file).expect("insert");

        set_content_hash(&conn, id, "computed-hash").expect("set hash");

        let stored = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(stored.content_hash, Some("computed-hash".to_string()));
    }

    #[test]
    fn stores_and_lists_the_image_and_source_url_columns() {
        let mut conn = connect_in_memory().expect("connect");
        let mut file = sample_file();
        file.render_snapshot_png = Some(vec![1, 2, 3]);
        file.custom_image_png = Some(vec![4, 5, 6]);
        file.source_url = Some("https://example.com/model".to_string());
        let id = insert_file(&mut conn, &file).expect("insert");

        let stored = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(stored.render_snapshot_png, Some(vec![1, 2, 3]));
        assert_eq!(stored.custom_image_png, Some(vec![4, 5, 6]));
        assert_eq!(
            stored.source_url,
            Some("https://example.com/model".to_string())
        );
    }

    #[test]
    fn init_migrates_a_pre_existing_database_missing_the_new_columns() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("open");
        conn.execute_batch(
            "CREATE TABLE files (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                path TEXT NOT NULL UNIQUE,
                file_type TEXT NOT NULL CHECK (file_type IN ('3mf', 'stl')),
                folder_id INTEGER,
                origin TEXT NOT NULL DEFAULT 'local',
                sync_status TEXT NOT NULL DEFAULT 'local-only',
                cloud_id TEXT,
                file_size_bytes INTEGER NOT NULL,
                dimension_x_mm REAL,
                dimension_y_mm REAL,
                dimension_z_mm REAL,
                volume_cm3 REAL,
                object_count INTEGER,
                thumbnail_png BLOB,
                imported_at TEXT NOT NULL,
                file_modified_at TEXT
            );
            INSERT INTO files (name, path, file_type, file_size_bytes, imported_at)
            VALUES ('old.3mf', '/tmp/old.3mf', '3mf', 100, '2020-01-01T00:00:00Z');",
        )
        .expect("seed old schema");

        repository::init(&mut conn).expect("init should migrate, not fail");

        let file = get_file(&conn, 1).expect("query").expect("present");
        assert_eq!(file.print_status, "not_printed");
        assert_eq!(file.last_viewed_at, None);
        assert_eq!(file.creator, None);
        assert_eq!(file.content_hash, None);
        assert_eq!(file.queue_position, None);
        assert_eq!(file.plate_count, None);
    }

    #[test]
    fn set_custom_image_png_updates_the_image() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        set_custom_image_png(&conn, id, &[9, 9, 9]).expect("update");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(file.custom_image_png, Some(vec![9, 9, 9]));
    }

    #[test]
    fn set_render_snapshot_png_updates_the_image() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        set_render_snapshot_png(&conn, id, &[7, 7, 7]).expect("update");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(file.render_snapshot_png, Some(vec![7, 7, 7]));
    }

    #[test]
    fn set_source_url_updates_and_clears_the_url() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        set_source_url(&conn, id, Some("https://example.com/model")).expect("set");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(
            file.source_url,
            Some("https://example.com/model".to_string())
        );

        set_source_url(&conn, id, None).expect("clear");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(file.source_url, None);
    }

    #[test]
    fn set_queue_position_stores_and_clears_the_position() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");

        set_queue_position(&conn, id, Some(3)).expect("set position");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(file.queue_position, Some(3));

        set_queue_position(&conn, id, None).expect("clear position");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(file.queue_position, None);
    }

    #[test]
    fn max_queue_position_returns_the_highest_value_or_none() {
        let mut conn = connect_in_memory().expect("connect");
        assert_eq!(max_queue_position(&conn).expect("query"), None);

        let id_a = insert_file(&mut conn, &sample_file()).expect("insert a");
        let mut b = sample_file();
        b.name = "second.3mf".to_string();
        b.path = "/tmp/second.3mf".to_string();
        let id_b = insert_file(&mut conn, &b).expect("insert b");

        set_queue_position(&conn, id_a, Some(1)).expect("set a");
        set_queue_position(&conn, id_b, Some(5)).expect("set b");

        assert_eq!(max_queue_position(&conn).expect("query"), Some(5));
    }

    #[test]
    fn set_print_status_to_printed_clears_the_queue_position() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");
        set_queue_position(&conn, id, Some(2)).expect("set position");

        set_print_status(&conn, id, "printed").expect("mark printed");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(file.print_status, "printed");
        assert_eq!(file.queue_position, None);
    }

    #[test]
    fn set_print_status_to_not_printed_keeps_the_queue_position() {
        let mut conn = connect_in_memory().expect("connect");
        let id = insert_file(&mut conn, &sample_file()).expect("insert");
        set_queue_position(&conn, id, Some(2)).expect("set position");

        set_print_status(&conn, id, "not_printed").expect("mark not printed");
        let file = get_file(&conn, id).expect("query").expect("present");
        assert_eq!(file.queue_position, Some(2));
    }

    #[test]
    fn soft_delete_and_restore_file_roundtrips() {
        let mut conn = connect_in_memory().expect("connect");
        let file = sample_file();
        let id = repository::insert_file(&mut conn, &file).unwrap();

        repository::soft_delete_file(&conn, id, Some("/trash/1-test.3mf"), "2026-01-01T00:00:00Z")
            .unwrap();
        let fetched = repository::get_file(&conn, id).unwrap().unwrap();
        assert_eq!(fetched.deleted_at.as_deref(), Some("2026-01-01T00:00:00Z"));
        assert_eq!(fetched.trash_path.as_deref(), Some("/trash/1-test.3mf"));

        let visible = repository::list_files(&conn).unwrap();
        assert!(
            visible.iter().all(|f| f.id != id),
            "geloeschte Datei darf nicht in list_files erscheinen"
        );

        let trashed = repository::list_trash(&conn).unwrap();
        let trashed_entry = trashed
            .iter()
            .find(|f| f.id == id)
            .expect("geloeschte Datei muss in list_trash erscheinen");
        assert_eq!(
            trashed_entry.deleted_at.as_deref(),
            Some("2026-01-01T00:00:00Z")
        );
        assert_eq!(
            trashed_entry.trash_path.as_deref(),
            Some("/trash/1-test.3mf")
        );

        repository::restore_file(&conn, id, None).unwrap();
        let restored = repository::get_file(&conn, id).unwrap().unwrap();
        assert!(restored.deleted_at.is_none());
        assert!(restored.trash_path.is_none());
    }

    #[test]
    fn current_path_uses_the_trash_copy_only_for_a_trashed_file() {
        let mut conn = connect_in_memory().expect("connect");
        let file = sample_file();
        let id = repository::insert_file(&mut conn, &file).unwrap();
        let live = repository::get_file(&conn, id).unwrap().unwrap();
        assert_eq!(live.current_path(), live.path);

        // A stray value in trash_path must never be used while the file is not trashed.
        conn.execute(
            "UPDATE files SET trash_path = '{\"total_weight_g\":1}' WHERE id = ?1",
            [id],
        )
        .unwrap();
        let stray = repository::get_file(&conn, id).unwrap().unwrap();
        assert_eq!(stray.current_path(), stray.path);

        repository::soft_delete_file(&conn, id, Some("/trash/1-test.3mf"), "2026-01-01T00:00:00Z")
            .unwrap();
        let trashed = repository::get_file(&conn, id).unwrap().unwrap();
        assert_eq!(trashed.current_path(), "/trash/1-test.3mf");

        repository::soft_delete_file(&conn, id, None, "2026-01-01T00:00:00Z").unwrap();
        let unreachable = repository::get_file(&conn, id).unwrap().unwrap();
        assert_eq!(unreachable.current_path(), unreachable.path);
    }

    #[test]
    fn soft_delete_without_trash_path_roundtrips_for_unreachable_source_files() {
        // Covers the case where the original path was unreachable when deleting (e.g.
        // a renamed cloud mount) - nothing to move, trash_path stays NULL, and the
        // entry still goes to the trash instead of being hard-deleted.
        let mut conn = connect_in_memory().expect("connect");
        let file = sample_file();
        let id = repository::insert_file(&mut conn, &file).unwrap();

        repository::soft_delete_file(&conn, id, None, "2026-01-01T00:00:00Z").unwrap();
        let fetched = repository::get_file(&conn, id).unwrap().unwrap();
        assert_eq!(fetched.deleted_at.as_deref(), Some("2026-01-01T00:00:00Z"));
        assert!(fetched.trash_path.is_none());

        let trashed = repository::list_trash(&conn).unwrap();
        assert!(
            trashed.iter().any(|f| f.id == id),
            "auch ohne trash_path muss die Datei im Papierkorb erscheinen"
        );

        repository::restore_file(&conn, id, None).unwrap();
        let restored = repository::get_file(&conn, id).unwrap().unwrap();
        assert!(restored.deleted_at.is_none());
        assert!(restored.trash_path.is_none());
        assert_eq!(
            restored.path, file.path,
            "Pfad bleibt unveraendert, da nie verschoben wurde"
        );
    }

    #[test]
    fn list_files_by_ids_preserves_requested_order_and_loads_tags() {
        let mut conn = connect_in_memory().expect("connect");
        let mut file_a = sample_file();
        file_a.path = "/tmp/a.3mf".to_string();
        file_a.name = "a.3mf".to_string();
        let mut file_b = sample_file();
        file_b.path = "/tmp/b.3mf".to_string();
        file_b.name = "b.3mf".to_string();
        let mut file_c = sample_file();
        file_c.path = "/tmp/c.3mf".to_string();
        file_c.name = "c.3mf".to_string();

        let id_a = insert_file(&mut conn, &file_a).expect("insert a");
        let id_b = insert_file(&mut conn, &file_b).expect("insert b");
        let id_c = insert_file(&mut conn, &file_c).expect("insert c");

        // Deliberately NOT requested in insert/id order - simulates a collection order
        // that differs from the files.id order.
        let requested = vec![id_c, id_a, id_b];
        let result = list_files_by_ids(&conn, &requested).expect("query");

        assert_eq!(result.len(), 3);
        assert_eq!(result[0].id, id_c);
        assert_eq!(result[1].id, id_a);
        assert_eq!(result[2].id, id_b);
        assert_eq!(result[0].tags, vec!["cube".to_string(), "test".to_string()]);
    }

    #[test]
    fn list_files_by_ids_returns_empty_vec_for_empty_input() {
        let conn = connect_in_memory().expect("connect");
        let result = list_files_by_ids(&conn, &[]).expect("query");
        assert!(result.is_empty());
    }

    #[test]
    fn insert_and_list_print_log_entries_for_a_file() {
        let mut conn = connect_in_memory().expect("connect");
        let file_id = insert_file(&mut conn, &sample_file()).expect("insert file");

        let id1 = insert_print_log_entry(
            &conn,
            &NewPrintLogEntry {
                file_id,
                printed_at: "2026-09-01T10:00:00Z".to_string(),
                note: Some("Erster Versuch, Stringing an Bruecken".to_string()),
                photo_png: None,
            },
        )
        .expect("insert entry 1");
        let id2 = insert_print_log_entry(
            &conn,
            &NewPrintLogEntry {
                file_id,
                printed_at: "2026-09-05T10:00:00Z".to_string(),
                note: None,
                photo_png: Some(vec![1, 2, 3]),
            },
        )
        .expect("insert entry 2");

        let entries = list_print_log_entries(&conn, file_id).expect("list entries");

        assert_eq!(entries.len(), 2);
        // newest first
        assert_eq!(entries[0].id, id2);
        assert_eq!(entries[0].photo_png, Some(vec![1, 2, 3]));
        assert_eq!(entries[1].id, id1);
        assert_eq!(
            entries[1].note.as_deref(),
            Some("Erster Versuch, Stringing an Bruecken")
        );
    }

    #[test]
    fn delete_print_log_entry_removes_only_that_entry() {
        let mut conn = connect_in_memory().expect("connect");
        let file_id = insert_file(&mut conn, &sample_file()).expect("insert file");
        let id1 = insert_print_log_entry(
            &conn,
            &NewPrintLogEntry {
                file_id,
                printed_at: "2026-09-01T10:00:00Z".to_string(),
                note: None,
                photo_png: None,
            },
        )
        .expect("insert entry 1");
        let _id2 = insert_print_log_entry(
            &conn,
            &NewPrintLogEntry {
                file_id,
                printed_at: "2026-09-02T10:00:00Z".to_string(),
                note: None,
                photo_png: None,
            },
        )
        .expect("insert entry 2");

        delete_print_log_entry(&conn, id1).expect("delete entry 1");

        let entries = list_print_log_entries(&conn, file_id).expect("list entries");
        assert_eq!(entries.len(), 1);
        assert_ne!(entries[0].id, id1);
    }

    #[test]
    fn deleting_a_file_cascades_to_its_print_log_entries() {
        let mut conn = connect_in_memory().expect("connect");
        let file_id = insert_file(&mut conn, &sample_file()).expect("insert file");
        insert_print_log_entry(
            &conn,
            &NewPrintLogEntry {
                file_id,
                printed_at: "2026-09-01T10:00:00Z".to_string(),
                note: None,
                photo_png: None,
            },
        )
        .expect("insert entry");

        delete_file(&conn, file_id).expect("delete file");

        let entries =
            list_print_log_entries(&conn, file_id).expect("list entries after file deletion");
        assert!(entries.is_empty());
    }

    fn tags_of(conn: &rusqlite::Connection, file_id: i64) -> Vec<String> {
        let mut tags: Vec<String> = list_all_file_tags(conn)
            .expect("tags")
            .into_iter()
            .filter(|(fid, _)| *fid == file_id)
            .map(|(_, t)| t)
            .collect();
        tags.sort();
        tags
    }

    fn tag_names(conn: &rusqlite::Connection) -> Vec<String> {
        list_tag_counts(conn)
            .expect("counts")
            .into_iter()
            .map(|t| t.name)
            .collect()
    }

    #[test]
    fn merge_moves_alias_tag_links_onto_the_canonical_tag() {
        let mut conn = connect_in_memory().expect("connect");
        let a = repository::test_insert_minimal_file(&conn, "/tmp/a.3mf", None).expect("a");
        let b = repository::test_insert_minimal_file(&conn, "/tmp/b.3mf", None).expect("b");
        // "miniature" (not "mini"): "mini" is an ambiguous alias and deliberately left
        // alone when merging, see merge_leaves_ambiguous_aliases_untouched_but_still_merges_others.
        add_tag_to_file(&conn, a, "miniature").expect("tag a");
        add_tag_to_file(&conn, b, "miniatur").expect("tag b");

        let merged = merge_auto_tag_aliases(&mut conn).expect("merge");

        assert_eq!(merged, 1);
        assert_eq!(tags_of(&conn, a), vec!["miniatur".to_string()]);
        assert_eq!(tags_of(&conn, b), vec!["miniatur".to_string()]);
        assert!(!tag_names(&conn).contains(&"miniature".to_string()));
    }

    #[test]
    fn merge_does_not_duplicate_when_a_file_has_both_alias_and_canonical() {
        let mut conn = connect_in_memory().expect("connect");
        let a = repository::test_insert_minimal_file(&conn, "/tmp/a.3mf", None).expect("a");
        add_tag_to_file(&conn, a, "miniature").expect("alias");
        add_tag_to_file(&conn, a, "miniatur").expect("canonical");

        merge_auto_tag_aliases(&mut conn).expect("merge");

        assert_eq!(tags_of(&conn, a), vec!["miniatur".to_string()]);
    }

    #[test]
    fn merge_creates_the_canonical_tag_if_only_an_alias_exists() {
        let mut conn = connect_in_memory().expect("connect");
        let a = repository::test_insert_minimal_file(&conn, "/tmp/a.3mf", None).expect("a");
        add_tag_to_file(&conn, a, "Multipart").expect("alias");

        merge_auto_tag_aliases(&mut conn).expect("merge");

        assert_eq!(tags_of(&conn, a), vec!["mehrteilig".to_string()]);
        assert_eq!(tag_names(&conn), vec!["mehrteilig".to_string()]);
    }

    #[test]
    fn merge_is_idempotent_and_leaves_other_tags_alone() {
        let mut conn = connect_in_memory().expect("connect");
        let a = repository::test_insert_minimal_file(&conn, "/tmp/a.3mf", None).expect("a");
        // "grand format" (not "large"/"grande" - ambiguous, see above).
        add_tag_to_file(&conn, a, "grand format").expect("alias");
        add_tag_to_file(&conn, a, "Zierde").expect("other");

        assert_eq!(merge_auto_tag_aliases(&mut conn).expect("first"), 1);
        assert_eq!(merge_auto_tag_aliases(&mut conn).expect("second"), 0);
        assert_eq!(
            tags_of(&conn, a),
            vec!["Zierde".to_string(), "grossformat".to_string()]
        );
    }

    #[test]
    fn merge_folds_hand_tags_named_like_new_dictionary_entries() {
        let mut conn = connect_in_memory().expect("connect");
        let a = repository::test_insert_minimal_file(&conn, "/tmp/a.3mf", None).expect("a");
        let b = repository::test_insert_minimal_file(&conn, "/tmp/b.3mf", None).expect("b");
        add_tag_to_file(&conn, a, "Lid").expect("lid");
        add_tag_to_file(&conn, a, "deckel").expect("deckel");
        add_tag_to_file(&conn, b, "couvercle").expect("couvercle");
        add_tag_to_file(&conn, b, "Vase").expect("vase");
        add_tag_to_file(&conn, b, "holder").expect("holder stays");

        assert_eq!(merge_auto_tag_aliases(&mut conn).expect("first"), 3);
        assert_eq!(merge_auto_tag_aliases(&mut conn).expect("second"), 0);

        assert_eq!(tags_of(&conn, a), vec!["deckel".to_string()]);
        let mut b_tags = tags_of(&conn, b);
        b_tags.sort();
        assert_eq!(
            b_tags,
            vec![
                "deckel".to_string(),
                "holder".to_string(),
                "vase".to_string()
            ]
        );
        let mut names = tag_names(&conn);
        names.sort();
        assert_eq!(
            names,
            vec![
                "deckel".to_string(),
                "holder".to_string(),
                "vase".to_string()
            ]
        );
    }

    #[test]
    fn merge_leaves_ambiguous_aliases_untouched_but_still_merges_unambiguous_ones() {
        let mut conn = connect_in_memory().expect("connect");
        let a = repository::test_insert_minimal_file(&conn, "/tmp/a.3mf", None).expect("a");
        add_tag_to_file(&conn, a, "mini").expect("mini");
        add_tag_to_file(&conn, a, "large").expect("large");
        add_tag_to_file(&conn, a, "grande").expect("grande");
        add_tag_to_file(&conn, a, "multipart").expect("multipart");

        let merged = merge_auto_tag_aliases(&mut conn).expect("merge");

        assert_eq!(merged, 1, "nur 'multipart' soll zusammengelegt werden");
        let mut names = tag_names(&conn);
        names.sort();
        assert_eq!(
            names,
            vec![
                "grande".to_string(),
                "large".to_string(),
                "mehrteilig".to_string(),
                "mini".to_string(),
            ]
        );
    }

    #[test]
    fn connect_merges_aliases_that_are_already_in_the_database() {
        let path = std::env::temp_dir().join(format!(
            "merge_on_connect_{}.db",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let conn = connect(&path).expect("connect 1");
            let a = repository::test_insert_minimal_file(&conn, "/tmp/a.3mf", None).expect("a");
            add_tag_to_file(&conn, a, "multicolor").expect("alias");
        }
        let conn = connect(&path).expect("connect 2");
        assert_eq!(tag_names(&conn), vec!["mehrfarbig".to_string()]);
        drop(conn);
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod read_only_tests;

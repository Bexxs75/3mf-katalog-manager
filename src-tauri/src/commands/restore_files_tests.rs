//! "Undo" after moving models to the trash: what a batch restore brings back.
//! Real files in throw-away folders, the desktop commands' own code paths.
use super::*;
use katalog_core::db::bundles::{self, BundleKind};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

struct World {
    tmp: PathBuf,
    conn: Connection,
    base: PathBuf,
    trash: PathBuf,
    base_id: i64,
}
impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.tmp);
    }
}
impl World {
    fn new(name: &str) -> Self {
        let tmp = unique_test_dir(name);
        let tmp = tmp.canonicalize().unwrap_or(tmp);
        let (base, trash) = (tmp.join("catalog"), tmp.join("trash"));
        for dir in [&base, &trash, &tmp.join("outside")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let conn = db::connect_in_memory().unwrap();
        db::printer_link::set_setting(
            &conn,
            folders::SETTING_CATALOG_BASE_DIR,
            &base.to_string_lossy(),
        )
        .unwrap();
        let base_id =
            db::insert_folder_with_parent(&conn, "catalog", None, &base.to_string_lossy()).unwrap();
        Self {
            tmp,
            conn,
            base,
            trash,
            base_id,
        }
    }
    fn folder(&self, parent: i64, parent_path: &Path, name: &str) -> (i64, PathBuf) {
        let path = parent_path.join(name);
        std::fs::create_dir_all(&path).unwrap();
        (
            db::insert_folder_with_parent(&self.conn, name, Some(parent), &path.to_string_lossy())
                .unwrap(),
            path,
        )
    }
    fn model(&self, dir: &Path, folder: i64, name: &str) -> (i64, PathBuf) {
        let path = dir.join(name);
        std::fs::write(&path, name.as_bytes()).unwrap();
        (
            db::test_insert_minimal_file(&self.conn, &path.to_string_lossy(), Some(folder))
                .unwrap(),
            path,
        )
    }
    fn companion(&self, model: i64, name: &str) {
        let source = self.tmp.join("outside").join(name);
        std::fs::write(&source, PNG).unwrap();
        add_companion_with_conn(&self.conn, model, &source, &[]).unwrap();
    }
    fn file(&self, id: i64) -> db::models::FileRecord {
        db::get_file(&self.conn, id).unwrap().unwrap()
    }
    fn tags(&self, id: i64) -> Vec<String> {
        let mut tags: Vec<String> = db::list_all_file_tags(&self.conn)
            .unwrap()
            .into_iter()
            .filter(|(file, _)| *file == id)
            .map(|(_, tag)| tag)
            .collect();
        tags.sort();
        tags
    }
    fn count(&self, sql: &str, id: i64) -> i64 {
        self.conn.query_row(sql, [id], |row| row.get(0)).unwrap()
    }
    /// Companion rows of a model as (name, still in the trash, file is where the row says).
    fn companions(&self, model: i64) -> Vec<(String, bool, bool)> {
        db::companions::list_companions(&self.conn, model)
            .unwrap()
            .into_iter()
            .map(|row| {
                (
                    row.name.clone(),
                    row.deleted_at.is_some(),
                    Path::new(row.trash_path.as_deref().unwrap_or(&row.path)).exists(),
                )
            })
            .collect()
    }
    fn statuses(&self, ids: &[i64]) -> Vec<(&'static str, Option<String>)> {
        trash::restore_files_with_conn(&self.conn, ids.iter().map(i64::to_string).collect(), &[])
            .into_iter()
            .map(|result| (result.status, result.reason))
            .collect()
    }
}

#[test]
fn undo_of_a_batch_delete_brings_back_folder_tags_bundle_collection_print_log_and_companions() {
    let w = World::new("undo_batch_delete");
    let (a_id, a_dir) = w.folder(w.base_id, &w.base, "A");
    let (one, one_path) = w.model(&a_dir, a_id, "one.3mf");
    let (two, two_path) = w.model(&a_dir, a_id, "two.3mf");
    let (three, three_path) = w.model(&w.base, w.base_id, "three.3mf");
    db::add_tag_to_file(&w.conn, one, "vase").unwrap();
    db::add_tag_to_file(&w.conn, one, "geschenk").unwrap();
    db::add_tag_to_file(&w.conn, three, "vase").unwrap();
    let bundle = bundles::create_bundle(
        &w.conn,
        "Set",
        BundleKind::Parts,
        &[one, two],
        "2026-11-28T10:00:00+00:00",
    )
    .unwrap();
    let collection =
        db::create_collection(&w.conn, "Favoriten", "2026-11-28T10:00:00+00:00").unwrap();
    db::add_file_to_collection(&w.conn, collection, two, 0).unwrap();
    w.conn.execute("INSERT INTO print_log (file_id, printed_at, note, created_at) VALUES (?1, 'p', 'PETG, 0.2 mm', 'c')", [one]).unwrap();
    w.conn.execute("UPDATE files SET print_status = 'printed', favorite = 1, source_url = 'https://example.org/m/1' WHERE id = ?1", [one]).unwrap();
    w.companion(one, "pic.png");

    trash::delete_files_with_conn(
        &w.conn,
        &w.trash,
        [one, two, three].iter().map(i64::to_string).collect(),
    )
    .unwrap();
    assert!([one, two, three]
        .iter()
        .all(|id| w.file(*id).deleted_at.is_some()));
    assert!(!one_path.exists() && !two_path.exists() && !three_path.exists());
    assert_eq!(
        w.companions(one),
        vec![("pic.png".to_string(), true, true)],
        "the companion went to the trash with its model"
    );
    assert!(
        db::list_collection_file_ids(&w.conn, collection)
            .unwrap()
            .is_empty(),
        "a model in the trash is not shown in its collection"
    );

    assert_eq!(w.statuses(&[one, two, three]), vec![("restored", None); 3]);

    for (id, path, folder) in [
        (one, &one_path, a_id),
        (two, &two_path, a_id),
        (three, &three_path, w.base_id),
    ] {
        let file = w.file(id);
        assert!(file.deleted_at.is_none() && file.trash_path.is_none());
        assert_eq!(file.path, path.to_string_lossy(), "same place as before");
        assert_eq!(
            file.folder_id,
            Some(folder),
            "same catalog folder as before"
        );
        assert!(path.exists());
    }
    assert_eq!(w.tags(one), vec!["geschenk", "vase"]);
    assert_eq!(w.tags(three), vec!["vase"]);
    let members: Vec<(i64, bool)> = bundles::get_bundle(&w.conn, bundle)
        .unwrap()
        .unwrap()
        .members
        .iter()
        .map(|m| (m.file_id, m.in_trash))
        .collect();
    assert_eq!(
        members,
        vec![(one, false), (two, false)],
        "the bundle is whole again"
    );
    assert_eq!(
        db::list_collection_file_ids(&w.conn, collection).unwrap(),
        vec![two]
    );
    assert_eq!(
        w.count(
            "SELECT COUNT(*) FROM print_log WHERE file_id = ?1 AND note = 'PETG, 0.2 mm'",
            one
        ),
        1
    );
    assert_eq!(w.count("SELECT COUNT(*) FROM files WHERE id = ?1 AND print_status = 'printed' AND favorite = 1 AND source_url = 'https://example.org/m/1'", one), 1);
    assert_eq!(
        w.companions(one),
        vec![("pic.png".to_string(), false, true)],
        "the companion is back beside its model"
    );
    assert_eq!(
        std::fs::read_dir(&w.trash).unwrap().count(),
        0,
        "nothing stays in the trash"
    );
}

#[test]
fn undo_of_a_folder_delete_recreates_the_folders_on_disk_and_in_the_catalog() {
    let w = World::new("undo_folder_delete");
    let (a_id, a_dir) = w.folder(w.base_id, &w.base, "A");
    let (b_id, b_dir) = w.folder(a_id, &a_dir, "B");
    let (one, one_path) = w.model(&a_dir, a_id, "one.3mf");
    let (two, two_path) = w.model(&b_dir, b_id, "two.3mf");
    db::add_tag_to_file(&w.conn, two, "tief").unwrap();

    let result = folder_trash::trash_folder_result_for_test(&w.conn, a_id, &w.trash, &[]).unwrap();
    assert_eq!(
        result["trashedFileIds"],
        serde_json::json!([one.to_string(), two.to_string()]),
        "the result names the models for the undo"
    );
    assert!(
        !a_dir.exists(),
        "the empty directories went with the models"
    );
    assert_eq!(
        w.count("SELECT COUNT(*) FROM folders WHERE id != ?1", w.base_id),
        0
    );

    assert_eq!(w.statuses(&[one, two]), vec![("restored", None); 2]);

    assert!(one_path.exists() && two_path.exists());
    let folder_path = |id: i64| -> String {
        w.conn
            .query_row(
                "SELECT path FROM folders WHERE id = ?1",
                [w.file(id).folder_id.expect("assigned to a folder again")],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(PathBuf::from(folder_path(one)), a_dir);
    assert_eq!(PathBuf::from(folder_path(two)), b_dir);
    assert_eq!(
        w.count("SELECT COUNT(*) FROM folders WHERE id != ?1", w.base_id),
        2,
        "A and B again, no duplicates"
    );
    assert_eq!(
        w.count(
            "SELECT COUNT(*) FROM folders WHERE parent_id = ?1",
            w.base_id
        ),
        1,
        "A hangs below the catalog folder again"
    );
    assert_eq!(w.tags(two), vec!["tief"]);
    assert_eq!(
        w.count(
            "SELECT COUNT(*) FROM folder_trash_origin WHERE file_id != ?1",
            0
        ),
        0
    );
}

#[test]
fn undo_with_a_taken_name_and_a_lost_trash_file_is_a_partial_result() {
    let w = World::new("undo_partial");
    let (taken, taken_path) = w.model(&w.base, w.base_id, "taken.3mf");
    let (lost, lost_path) = w.model(&w.base, w.base_id, "lost.3mf");
    let (fine, fine_path) = w.model(&w.base, w.base_id, "fine.3mf");
    trash::delete_files_with_conn(
        &w.conn,
        &w.trash,
        [taken, lost, fine].iter().map(i64::to_string).collect(),
    )
    .unwrap();
    std::fs::write(&taken_path, b"a new file took the old name").unwrap();
    std::fs::remove_file(w.file(lost).trash_path.unwrap()).unwrap();

    assert_eq!(
        w.statuses(&[taken, lost, fine]),
        vec![
            ("renamed", None),
            ("failed", Some("source_missing".to_string())),
            ("restored", None)
        ]
    );

    assert_eq!(
        std::fs::read(&taken_path).unwrap(),
        b"a new file took the old name",
        "the occupant is never replaced"
    );
    let renamed = w.base.join("taken (wiederhergestellt).3mf");
    assert_eq!(std::fs::read(&renamed).unwrap(), b"taken.3mf");
    assert_eq!(w.file(taken).path, renamed.to_string_lossy());
    assert_eq!(w.file(taken).folder_id, Some(w.base_id));
    assert!(
        w.file(lost).deleted_at.is_some() && !lost_path.exists(),
        "the lost one stays a trash entry"
    );
    assert!(w.file(fine).deleted_at.is_none() && fine_path.exists());
}

#[test]
fn empty_root_keeps_trash_bytes_and_row_but_other_roots_restore() {
    let w = World::new("unmounted_restore");
    let (_, active) = w.model(&w.base, w.base_id, "active.stl");
    let (blocked, original) = w.model(&w.base, w.base_id, "blocked.stl");
    let outside = w.tmp.join("outside");
    let folder =
        db::insert_folder_with_parent(&w.conn, "outside", None, &outside.to_string_lossy())
            .unwrap();
    let (other, other_path) = w.model(&outside, folder, "other.stl");
    trash::delete_files_with_conn(
        &w.conn,
        &w.trash,
        vec![blocked.to_string(), other.to_string()],
    )
    .unwrap();
    std::fs::rename(&active, w.tmp.join("aside")).unwrap();
    let file = w.file(blocked);
    let path = file.trash_path.as_ref().unwrap();
    let error = trash::restore_file_with_conn(&w.conn, &file, blocked, &[]).unwrap_err();
    assert_eq!(error.message, "catalogRootNotMounted");
    assert_eq!(error.params, [w.base.to_string_lossy()]);
    assert_eq!(
        w.statuses(&[blocked, other, blocked]),
        [
            ("failed", Some("catalogRootNotMounted".into())),
            ("restored", None)
        ]
    );
    assert_eq!(std::fs::read(other_path).unwrap(), b"other.stl");
    assert!(w.file(blocked).deleted_at.is_some());
    assert_eq!(std::fs::read(path).unwrap(), b"blocked.stl");
    assert!(std::fs::read_dir(&w.base).unwrap().next().is_none());
    std::fs::rename(w.tmp.join("aside"), active).unwrap();
    assert_eq!(w.statuses(&[blocked]), [("restored", None)]);
    assert_eq!(std::fs::read(original).unwrap(), b"blocked.stl");
}

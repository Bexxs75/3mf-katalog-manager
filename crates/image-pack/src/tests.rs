use crate::install::{install_verified, validate_pack};
use crate::manifest::{self, webp_size};
use crate::source::{FetchError, IndexEntry, Source, INDEX_NAME};
use crate::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

// ---------- helpers ----------

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("image-pack-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    /// The folder an app would pass: does not exist yet.
    fn root(&self) -> PathBuf {
        self.0.join("image-packs")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A WebP header of the given size (lossless chunk) followed by `seed` filler; enough for the
/// checks, which read the header only.
fn webp(w: u32, h: u32, seed: u8, extra: usize) -> Vec<u8> {
    let mut payload = vec![0x2f];
    payload.extend(((w - 1) | ((h - 1) << 14)).to_le_bytes());
    payload.extend(vec![seed; extra]);
    if payload.len() % 2 == 1 {
        payload.push(0);
    }
    let mut out = b"RIFF".to_vec();
    out.extend((4 + 8 + payload.len() as u32).to_le_bytes());
    out.extend(b"WEBPVP8L");
    out.extend((payload.len() as u32).to_le_bytes());
    out.extend(payload);
    out
}

fn sha(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn manifest_with(id: &str, version: &str, images: &[(&str, &[u8], u32, u32)]) -> Value {
    json!({
        "schema": 1, "packId": id, "version": version, "vendor": "Fantasy Test Maker",
        "creditLine": "© Fantasy Test Maker (test)",
        "permission": { "text": "Test terms.", "date": "2026-12-07", "termsUrl": "https://example.invalid/terms" },
        "sourceUrl": "https://example.invalid/media",
        "images": images.iter().map(|(name, data, w, h)| json!({
            "imageId": name, "file": format!("{name}.webp"), "sha256": sha(data), "width": w, "height": h,
            "source": format!("https://example.invalid/media/{name}"), "models": ["Fantasy Printer"],
        })).collect::<Vec<_>>(),
    })
}

/// A valid one-picture pack: manifest and files.
fn good() -> (Value, Vec<(String, Vec<u8>)>) {
    let data = webp(64, 48, 1, 40);
    (manifest_with("acme-pack", "1.0.0", &[("acme-z1", &data, 64, 48)]), vec![("acme-z1.webp".into(), data)])
}

fn zip_of(manifest: &Value, files: &[(String, Vec<u8>)]) -> Vec<u8> {
    zip_raw(Some(&serde_json::to_vec(manifest).unwrap()), files)
}

fn zip_raw(manifest: Option<&[u8]>, files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    if let Some(bytes) = manifest {
        writer.start_file("manifest.json", options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    for (name, bytes) in files {
        writer.start_file(name.as_str(), options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn install(root: &Path, data: &[u8]) -> Result<InstalledPack, PackError> {
    install_verified(root, data, None, &|_| Ok(()))
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata").join(name)).unwrap()
}

fn fixture_key() -> String {
    String::from_utf8(fixture("test-key.pub")).unwrap().trim().to_string()
}

fn fixture_signature() -> String {
    String::from_utf8(fixture("dummy-pack-1.0.0.zip.sig")).unwrap().trim().to_string()
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
    names.sort();
    names
}

// ---------- the signed dummy pack (placeholder picture, no real product) ----------

#[test]
fn the_signed_dummy_pack_installs_lists_and_is_read_back() {
    let dir = TempDir::new("dummy");
    let zip = fixture("dummy-pack-1.0.0.zip");
    let pack = install_signed(&dir.root(), &zip, &fixture_signature(), &fixture_key()).unwrap();
    assert_eq!((pack.pack_id.as_str(), pack.version.as_str(), pack.images.len()), ("dummy-pack", "1.0.0", 1));
    assert!(pack.credit_line.contains("Fantasy Test Maker"));
    assert!(pack.size_bytes > 0);
    let listed = list_installed(&dir.root());
    assert_eq!(listed, vec![pack]);
    let image = read_image(&dir.root(), "fantasy-printer-1").unwrap();
    assert_eq!(webp_size(&image.bytes), Some((160, 120)), "a real encoded WebP");
    assert!(data_url(&image.bytes).starts_with("data:image/webp;base64,UklGR"));
    assert_eq!(entries(&dir.root()), vec!["dummy-pack"]);
}

#[test]
fn a_changed_pack_is_refused_by_the_signature() {
    let dir = TempDir::new("tamper");
    let mut zip = fixture("dummy-pack-1.0.0.zip");
    let last = zip.len() / 2;
    zip[last] ^= 0x01;
    assert_eq!(install_signed(&dir.root(), &zip, &fixture_signature(), &fixture_key()), Err(PackError::SignatureInvalid));
    assert!(list_installed(&dir.root()).is_empty());
    assert!(entries(&dir.root()).is_empty());
}

#[test]
fn a_wrong_key_or_broken_signature_text_is_refused() {
    let dir = TempDir::new("wrongkey");
    let zip = fixture("dummy-pack-1.0.0.zip");
    // The production key of the packs is not the test key: a pack signed with the test key is refused.
    let app_key = crate::PACK_PUBKEY;
    assert_eq!(install_signed(&dir.root(), &zip, &fixture_signature(), app_key), Err(PackError::SignatureInvalid));
    assert_eq!(install_signed(&dir.root(), &zip, "not base64 !!", &fixture_key()), Err(PackError::SignatureInvalid));
    assert_eq!(install_signed(&dir.root(), &zip, "", &fixture_key()), Err(PackError::SignatureInvalid));
    assert_eq!(install_signed(&dir.root(), &zip, &fixture_signature(), "garbage"), Err(PackError::SignatureInvalid));
    assert!(entries(&dir.root()).is_empty());
}

#[test]
fn the_pack_key_is_a_valid_minisign_key_of_its_own_and_not_the_updater_key() {
    use base64::Engine;
    let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(crate::PACK_PUBKEY).unwrap()).unwrap();
    assert!(minisign_verify::PublicKey::decode(&text).is_ok());
    let config: Value = serde_json::from_str(include_str!("../../../src-tauri/tauri.conf.json")).unwrap();
    let updater_key = config["plugins"]["updater"]["pubkey"].as_str().unwrap();
    assert_ne!(crate::PACK_PUBKEY, updater_key);
    assert_ne!(crate::PACK_PUBKEY, fixture_key());
    // The updater's key does not verify a pack that was signed with another key either.
    let dir = TempDir::new("updkey");
    assert_eq!(install_signed(&dir.root(), &fixture("dummy-pack-1.0.0.zip"), &fixture_signature(), updater_key), Err(PackError::SignatureInvalid));
}

#[test]
fn a_local_file_needs_its_signature_file_and_the_same_checks() {
    let dir = TempDir::new("file");
    let file = dir.0.join("dummy-pack-1.0.0.zip");
    std::fs::write(&file, fixture("dummy-pack-1.0.0.zip")).unwrap();
    // No `.sig` next to it: no way in.
    assert_eq!(install_from_file(&dir.root(), &file, &fixture_key()), Err(PackError::SignatureInvalid));
    std::fs::write(dir.0.join("dummy-pack-1.0.0.zip.sig"), fixture_signature()).unwrap();
    assert_eq!(install_from_file(&dir.root(), &file, &fixture_key()).unwrap().pack_id, "dummy-pack");
    // A folder or a missing file is not a pack.
    assert!(install_from_file(&dir.root(), &dir.0, &fixture_key()).is_err());
    assert!(install_from_file(&dir.root(), &dir.0.join("nope.zip"), &fixture_key()).is_err());
}

// ---------- the manifest ----------

fn refused_manifest(change: impl FnOnce(&mut Value)) -> PackError {
    let (mut m, files) = good();
    change(&mut m);
    install(&TempDir::new("mf").root(), &zip_of(&m, &files)).unwrap_err()
}

#[test]
fn a_valid_pack_installs() {
    let (m, files) = good();
    let dir = TempDir::new("good");
    let pack = install(&dir.root(), &zip_of(&m, &files)).unwrap();
    assert_eq!(pack.images[0].image_id, "acme-z1");
    assert_eq!(pack.permission_date, "2026-12-07");
    assert_eq!(pack.terms_url.as_deref(), Some("https://example.invalid/terms"));
}

#[test]
fn every_manifest_rule_refuses() {
    use PackError::ManifestInvalid as Bad;
    assert_eq!(refused_manifest(|m| { m["extra"] = json!(1); }), Bad, "unknown field");
    assert_eq!(refused_manifest(|m| { m["images"][0]["extra"] = json!(1); }), Bad, "unknown image field");
    assert_eq!(refused_manifest(|m| { m["permission"]["extra"] = json!(1); }), Bad, "unknown permission field");
    assert_eq!(refused_manifest(|m| { m["schema"] = json!(2); }), Bad, "schema");
    assert_eq!(refused_manifest(|m| { m["packId"] = json!("../evil"); }), Bad, "pack id with path");
    assert_eq!(refused_manifest(|m| { m["packId"] = json!("A"); }), Bad, "pack id upper case / short");
    assert_eq!(refused_manifest(|m| { m["version"] = json!("1.0-beta"); }), Bad, "version");
    assert_eq!(refused_manifest(|m| { m["vendor"] = json!(" "); }), Bad, "vendor empty");
    assert_eq!(refused_manifest(|m| { m["creditLine"] = json!(""); }), Bad, "no credit line");
    assert_eq!(refused_manifest(|m| { m.as_object_mut().unwrap().remove("creditLine"); }), Bad, "credit line missing");
    assert_eq!(refused_manifest(|m| { m["permission"]["text"] = json!(""); }), Bad, "no terms text");
    assert_eq!(refused_manifest(|m| { m["permission"]["date"] = json!("07.12.2026"); }), Bad, "date format");
    assert_eq!(refused_manifest(|m| { m["permission"]["date"] = json!("2026-13-01"); }), Bad, "date month");
    assert_eq!(refused_manifest(|m| { m["permission"]["termsUrl"] = json!("javascript:alert(1)"); }), Bad, "terms url");
    assert_eq!(refused_manifest(|m| { m["sourceUrl"] = json!("http://example.invalid"); }), Bad, "source url not https");
    assert_eq!(refused_manifest(|m| { m["images"][0]["source"] = json!(""); }), Bad, "no source for a picture");
    assert_eq!(refused_manifest(|m| { m["images"][0]["models"] = json!([]); }), Bad, "no models");
    assert_eq!(refused_manifest(|m| { m["images"] = json!([]); }), Bad, "no images");
    assert_eq!(refused_manifest(|m| { m["images"][0]["imageId"] = json!("../x"); }), Bad, "image id with path");
    assert_eq!(refused_manifest(|m| { m["images"][0]["imageId"] = json!("UPPER"); }), Bad, "image id case");
    assert_eq!(refused_manifest(|m| { m["images"][0]["file"] = json!("sub/acme-z1.webp"); }), Bad, "file in folder");
    assert_eq!(refused_manifest(|m| { m["images"][0]["file"] = json!("..\\acme-z1.webp"); }), Bad, "backslash");
    assert_eq!(refused_manifest(|m| { m["images"][0]["file"] = json!("acme-z1.png"); }), Bad, "not webp by name");
    assert_eq!(refused_manifest(|m| { m["images"][0]["sha256"] = json!("ABC"); }), Bad, "hash form");
    assert_eq!(refused_manifest(|m| { m["images"][0]["width"] = json!(0); }), Bad, "zero width");
    assert_eq!(refused_manifest(|m| { m["images"][0]["width"] = json!(641); }), Bad, "too wide");
    assert_eq!(refused_manifest(|m| { let one = m["images"][0].clone(); m["images"].as_array_mut().unwrap().push(one); }), Bad, "duplicate id");
    assert_eq!(refused_manifest(|m| { m["images"][0]["width"] = json!(65); }), Bad, "size differs from the file header");
}

#[test]
fn a_pack_with_more_than_the_allowed_number_of_pictures_is_refused() {
    let (mut m, _) = good();
    let one = m["images"][0].clone();
    let many: Vec<Value> = (0..201).map(|i| { let mut v = one.clone(); v["imageId"] = json!(format!("p{i}")); v["file"] = json!(format!("p{i}.webp")); v }).collect();
    m["images"] = json!(many);
    assert_eq!(manifest::parse(&serde_json::to_vec(&m).unwrap()), Err(PackError::ManifestInvalid));
}

// ---------- the archive ----------

#[test]
fn picture_files_are_checked_strictly() {
    let dir = TempDir::new("files");
    let (m, files) = good();
    // Hash of the file differs from the manifest.
    let mut other = files.clone();
    other[0].1 = webp(64, 48, 9, 40);
    assert_eq!(install(&dir.root(), &zip_of(&m, &other)), Err(PackError::Corrupt));
    // Not a WebP, whatever the name says.
    let png = b"\x89PNG\r\n\x1a\n and more bytes to be long enough for a header check".to_vec();
    let mut m2 = m.clone();
    m2["images"][0]["sha256"] = json!(sha(&png));
    assert_eq!(install(&dir.root(), &zip_of(&m2, &[("acme-z1.webp".into(), png)])), Err(PackError::ManifestInvalid));
    // A WebP header with a wrong RIFF size.
    let mut bad = files[0].1.clone();
    bad.extend([0, 0]);
    let mut m3 = m.clone();
    m3["images"][0]["sha256"] = json!(sha(&bad));
    assert_eq!(install(&dir.root(), &zip_of(&m3, &[("acme-z1.webp".into(), bad)])), Err(PackError::ManifestInvalid));
    // Too large an edge, even if the manifest says the same.
    let wide = webp(700, 10, 1, 40);
    let m4 = manifest_with("acme-pack", "1.0.0", &[("acme-z1", &wide, 700, 10)]);
    assert_eq!(install(&dir.root(), &zip_of(&m4, &[("acme-z1.webp".into(), wide)])), Err(PackError::ManifestInvalid));
    // A listed picture is missing; an unlisted file is present.
    assert_eq!(install(&dir.root(), &zip_of(&m, &[])), Err(PackError::ManifestInvalid));
    let mut extra = files.clone();
    extra.push(("unlisted.webp".into(), webp(8, 8, 3, 20)));
    assert_eq!(install(&dir.root(), &zip_of(&m, &extra)), Err(PackError::ManifestInvalid));
    // No manifest at all, or one that is not JSON.
    assert_eq!(install(&dir.root(), &zip_raw(None, &files)), Err(PackError::ManifestInvalid));
    assert_eq!(install(&dir.root(), &zip_raw(Some(b"{not json"), &files)), Err(PackError::ManifestInvalid));
    // Not a zip at all.
    assert_eq!(install(&dir.root(), b"PK nonsense"), Err(PackError::Corrupt));
    assert!(entries(&dir.root()).is_empty(), "nothing was left behind: {:?}", entries(&dir.root()));
}

#[test]
fn path_tricks_in_archive_entry_names_are_refused() {
    let dir = TempDir::new("paths");
    let (m, files) = good();
    for name in ["../acme-z1.webp", "/acme-z1.webp", "sub/acme-z1.webp", "..\\acme-z1.webp", "C:acme-z1.webp", ".hidden.webp", "a/../acme-z1.webp", "manifest.json/../x.webp"] {
        let mut tricky = files.clone();
        tricky.push((name.to_string(), webp(8, 8, 3, 20)));
        assert_eq!(install(&dir.root(), &zip_of(&m, &tricky)), Err(PackError::ManifestInvalid), "{name}");
    }
    // The listed file itself under a path.
    let tricky = vec![("../acme-z1.webp".to_string(), files[0].1.clone())];
    assert!(install(&dir.root(), &zip_of(&m, &tricky)).is_err());
    assert!(entries(&dir.0).iter().all(|n| n == "image-packs"), "nothing escaped: {:?}", entries(&dir.0));
    assert!(entries(&dir.root()).is_empty());
}

#[test]
fn folders_and_links_in_the_archive_are_refused() {
    let dir = TempDir::new("kinds");
    let (m, files) = good();
    let options = zip::write::SimpleFileOptions::default();
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    writer.start_file("manifest.json", options).unwrap();
    writer.write_all(&serde_json::to_vec(&m).unwrap()).unwrap();
    writer.add_directory("sub/", options).unwrap();
    writer.start_file("acme-z1.webp", options).unwrap();
    writer.write_all(&files[0].1).unwrap();
    assert_eq!(install(&dir.root(), &writer.finish().unwrap().into_inner()), Err(PackError::ManifestInvalid));
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    writer.start_file("manifest.json", options).unwrap();
    writer.write_all(&serde_json::to_vec(&m).unwrap()).unwrap();
    writer.add_symlink("acme-z1.webp", "/etc/passwd", options).unwrap();
    assert_eq!(install(&dir.root(), &writer.finish().unwrap().into_inner()), Err(PackError::ManifestInvalid));
    assert!(entries(&dir.root()).is_empty());
}

#[test]
fn zip_bombs_are_stopped_by_counted_limits() {
    let dir = TempDir::new("bomb");
    let (m, _) = good();
    // One picture that unpacks far beyond its limit but packs to almost nothing.
    let huge = vec![0u8; 60 * 1024 * 1024];
    let zipped = zip_of(&m, &[("acme-z1.webp".into(), huge)]);
    assert!(zipped.len() < 200 * 1024, "the test archive is small: {}", zipped.len());
    assert_eq!(install(&dir.root(), &zipped), Err(PackError::TooLarge));
    // Many pictures that are each allowed but together exceed the total.
    let one = webp(8, 8, 0, 500 * 1024 - 100);
    let mut files = Vec::new();
    let mut images = Vec::new();
    for i in 0..60 {
        let name = format!("p{i}");
        let mut data = one.clone();
        data[40] = i as u8; // differs, still a valid header
        images.push((name.clone(), data.clone()));
        files.push((format!("{name}.webp"), data));
    }
    let specs: Vec<(&str, &[u8], u32, u32)> = images.iter().map(|(n, d)| (n.as_str(), d.as_slice(), 8, 8)).collect();
    let big = manifest_with("big-pack", "1.0.0", &specs);
    assert_eq!(install(&dir.root(), &zip_of(&big, &files)), Err(PackError::TooLarge));
    // More files than any manifest may list.
    let many: Vec<(String, Vec<u8>)> = (0..210).map(|i| (format!("f{i}.webp"), vec![0u8; 8])).collect();
    assert_eq!(install(&dir.root(), &zip_of(&m, &many)), Err(PackError::TooLarge));
    // The whole archive over the package limit is refused before it is opened.
    assert_eq!(validate_pack(&vec![0u8; 33 * 1024 * 1024]).err(), Some(PackError::TooLarge));
    assert!(entries(&dir.root()).is_empty());
}

#[test]
fn an_oversized_manifest_is_refused() {
    let dir = TempDir::new("bigmf");
    let (_, files) = good();
    let big = vec![b' '; 300 * 1024];
    assert_eq!(install(&dir.root(), &zip_raw(Some(&big), &files)), Err(PackError::TooLarge));
}

// ---------- installation is atomic ----------

#[test]
fn a_failed_install_leaves_nothing_and_keeps_the_old_pack() {
    let dir = TempDir::new("atomic");
    let (m, files) = good();
    install(&dir.root(), &zip_of(&m, &files)).unwrap();
    let before = list_installed(&dir.root());

    // A new version whose second file cannot be written: the old pack stays untouched.
    let a = webp(32, 32, 2, 30);
    let b = webp(40, 30, 3, 30);
    let next = manifest_with("acme-pack", "2.0.0", &[("acme-z1", &a, 32, 32), ("acme-z2", &b, 40, 30)]);
    let zip = zip_of(&next, &[("acme-z1.webp".into(), a), ("acme-z2.webp".into(), b)]);
    let result = install_verified(&dir.root(), &zip, None, &|written| {
        if written == 1 { Err(std::io::Error::other("simulated failure")) } else { Ok(()) }
    });
    assert!(matches!(result, Err(PackError::Write(_))), "{result:?}");
    assert_eq!(list_installed(&dir.root()), before);
    assert_eq!(entries(&dir.root()), vec!["acme-pack"], "no staging folder remains");
    assert!(read_image(&dir.root(), "acme-z2").is_err());

    // A first install that fails leaves no folder at all.
    let fresh = TempDir::new("atomic2");
    let result = install_verified(&fresh.root(), &zip, None, &|_| Err(std::io::Error::other("disk gone")));
    assert!(matches!(result, Err(PackError::Write(_))));
    assert!(entries(&fresh.root()).is_empty());
    assert!(list_installed(&fresh.root()).is_empty());

    // The same pack installs later; a newer version replaces the old one completely.
    let pack = install(&dir.root(), &zip).unwrap();
    assert_eq!((pack.version.as_str(), pack.images.len()), ("2.0.0", 2));
    assert_eq!(entries(&dir.root()), vec!["acme-pack"]);
    assert_eq!(entries(&dir.root().join("acme-pack")), vec!["acme-z1.webp", "acme-z2.webp", "manifest.json"]);
}

#[test]
fn leftovers_of_an_interrupted_install_are_cleaned_up() {
    let dir = TempDir::new("left");
    let root = dir.root();
    std::fs::create_dir_all(root.join(".staging-1-2/acme-pack")).unwrap();
    std::fs::create_dir_all(root.join(".old-1-2")).unwrap();
    let (m, files) = good();
    install(&root, &zip_of(&m, &files)).unwrap();
    assert_eq!(entries(&root), vec!["acme-pack"]);
}

#[test]
fn the_pack_the_listing_promised_is_checked_before_anything_is_written() {
    let dir = TempDir::new("expect");
    let (m, files) = good();
    let zip = zip_of(&m, &files);
    let result = install_verified(&dir.root(), &zip, Some(("acme-pack", "9.9.9")), &|_| Ok(()));
    assert_eq!(result, Err(PackError::ManifestInvalid));
    let result = install_verified(&dir.root(), &zip, Some(("other-pack", "1.0.0")), &|_| Ok(()));
    assert_eq!(result, Err(PackError::ManifestInvalid));
    assert!(entries(&dir.root()).is_empty());
}

// ---------- listing, reading and removing ----------

#[test]
fn removing_a_pack_cleans_up_and_never_leaves_the_folder() {
    let dir = TempDir::new("remove");
    let (m, files) = good();
    install(&dir.root(), &zip_of(&m, &files)).unwrap();
    assert_eq!(list_installed(&dir.root()).len(), 1);
    remove(&dir.root(), "acme-pack").unwrap();
    assert!(list_installed(&dir.root()).is_empty());
    assert!(entries(&dir.root()).is_empty(), "{:?}", entries(&dir.root()));
    assert_eq!(read_image(&dir.root(), "acme-z1"), Err(PackError::NotInstalled));
    assert_eq!(remove(&dir.root(), "acme-pack"), Err(PackError::NotInstalled));
}

#[test]
fn removing_and_reading_take_ids_only_never_paths() {
    let dir = TempDir::new("ids");
    let (m, files) = good();
    install(&dir.root(), &zip_of(&m, &files)).unwrap();
    std::fs::write(dir.0.join("outside.webp"), webp(8, 8, 1, 10)).unwrap();
    std::fs::create_dir_all(dir.0.join("victim")).unwrap();
    for bad in ["..", "../victim", "../image-packs/acme-pack", "/", "acme-pack/..", "", "a", "ACME-PACK"] {
        assert_eq!(remove(&dir.root(), bad), Err(PackError::NotInstalled), "{bad}");
    }
    for bad in ["../outside", "../../etc/passwd", "acme-z1/../acme-z1", "/acme-z1", "acme-z1.webp", ""] {
        assert!(read_image(&dir.root(), bad).is_err(), "{bad}");
    }
    assert!(dir.0.join("victim").is_dir() && dir.0.join("outside.webp").is_file());
    assert_eq!(list_installed(&dir.root()).len(), 1);
}

#[test]
fn a_picture_changed_on_disk_is_not_served() {
    let dir = TempDir::new("disk");
    let (m, files) = good();
    install(&dir.root(), &zip_of(&m, &files)).unwrap();
    assert!(read_image(&dir.root(), "acme-z1").is_ok());
    let file = dir.root().join("acme-pack/acme-z1.webp");
    std::fs::write(&file, webp(64, 48, 7, 40)).unwrap();
    assert_eq!(read_image(&dir.root(), "acme-z1"), Err(PackError::Corrupt));
    std::fs::remove_file(&file).unwrap();
    assert_eq!(read_image(&dir.root(), "acme-z1"), Err(PackError::Corrupt));
    assert_eq!(read_image(&dir.root(), "unknown-id"), Err(PackError::NotInstalled));
}

#[test]
fn listing_ignores_folders_that_are_not_valid_packs() {
    let dir = TempDir::new("junk");
    let root = dir.root();
    let (m, files) = good();
    install(&root, &zip_of(&m, &files)).unwrap();
    std::fs::create_dir_all(root.join("no-manifest")).unwrap();
    std::fs::create_dir_all(root.join("wrong-name")).unwrap();
    std::fs::write(root.join("wrong-name/manifest.json"), serde_json::to_vec(&m).unwrap()).unwrap(); // names acme-pack
    std::fs::create_dir_all(root.join("broken-json")).unwrap();
    std::fs::write(root.join("broken-json/manifest.json"), b"{").unwrap();
    std::fs::write(root.join("stray-file"), b"x").unwrap();
    let ids: Vec<String> = list_installed(&root).into_iter().map(|p| p.pack_id).collect();
    assert_eq!(ids, vec!["acme-pack"]);
    assert!(list_installed(&dir.0.join("never-created")).is_empty());
}

// ---------- WebP header ----------

#[test]
fn webp_headers_are_read_without_decoding() {
    assert_eq!(webp_size(&webp(160, 120, 0, 10)), Some((160, 120)));
    // Extended and lossy headers.
    let mut x = b"RIFF".to_vec();
    x.extend(22u32.to_le_bytes());
    x.extend(b"WEBPVP8X");
    x.extend(10u32.to_le_bytes());
    x.extend([0, 0, 0, 0]);
    x.extend([99, 0, 0]);
    x.extend([49, 0, 0]);
    assert_eq!(webp_size(&x), Some((100, 50)));
    let mut l = b"RIFF".to_vec();
    l.extend(22u32.to_le_bytes());
    l.extend(b"WEBPVP8 ");
    l.extend(10u32.to_le_bytes());
    l.extend([0, 0, 0, 0x9d, 0x01, 0x2a]);
    l.extend(200u16.to_le_bytes());
    l.extend(100u16.to_le_bytes());
    assert_eq!(webp_size(&l), Some((200, 100)));
    for junk in [&b""[..], b"RIFF", b"GIF89a....................................", &[0u8; 40][..]] {
        assert_eq!(webp_size(junk), None);
    }
}

// ---------- the pack source ----------

type Served = Vec<(String, Result<Vec<u8>, u16>)>;

struct Fixtures {
    files: Mutex<Served>,
}

impl Source for Fixtures {
    fn fetch(&self, name: &str, limit: u64) -> Result<Vec<u8>, FetchError> {
        let files = self.files.lock().unwrap();
        match files.iter().find(|(n, _)| n == name) {
            None => Err(FetchError::NotFound),
            Some((_, Err(status))) => Err(FetchError::Status(*status)),
            Some((_, Ok(bytes))) if bytes.len() as u64 > limit => Err(FetchError::TooLong),
            Some((_, Ok(bytes))) => Ok(bytes.clone()),
        }
    }
}

fn entry(zip: &[u8], version: &str) -> IndexEntry {
    IndexEntry { pack_id: "dummy-pack".into(), version: version.into(), vendor: "Fantasy Test Maker".into(), size: zip.len() as u64, sha256: sha(zip), signature: fixture_signature() }
}

fn source_with(entries: &[IndexEntry], zip: &[u8], version: &str) -> Fixtures {
    let index = json!({ "schema": 1, "packs": entries });
    Fixtures { files: Mutex::new(vec![(INDEX_NAME.into(), Ok(serde_json::to_vec(&index).unwrap())), (format!("dummy-pack-{version}.zip"), Ok(zip.to_vec()))]) }
}

#[test]
fn a_pack_of_the_listing_is_downloaded_checked_and_installed() {
    let dir = TempDir::new("source");
    let zip = fixture("dummy-pack-1.0.0.zip");
    let source = source_with(&[entry(&zip, "1.0.0")], &zip, "1.0.0");
    let offered = available_packs(&source).unwrap();
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0].file_name(), "dummy-pack-1.0.0.zip");
    let pack = install_from_source(&dir.root(), &source, "dummy-pack", &fixture_key()).unwrap();
    assert_eq!(pack.pack_id, "dummy-pack");
    assert_eq!(install_from_source(&dir.root(), &source, "other-pack", &fixture_key()), Err(PackError::NotPublished));
}

#[test]
fn a_broken_download_or_listing_installs_nothing() {
    let dir = TempDir::new("source-bad");
    let zip = fixture("dummy-pack-1.0.0.zip");
    // Hash in the listing does not match the file.
    let mut wrong_hash = entry(&zip, "1.0.0");
    wrong_hash.sha256 = sha(b"other");
    let s = source_with(&[wrong_hash], &zip, "1.0.0");
    assert_eq!(install_from_source(&dir.root(), &s, "dummy-pack", &fixture_key()), Err(PackError::Corrupt));
    // Size in the listing is smaller than the file: the download is cut off as too long.
    let mut small = entry(&zip, "1.0.0");
    small.size = 10;
    let s = source_with(&[small], &zip, "1.0.0");
    assert_eq!(install_from_source(&dir.root(), &s, "dummy-pack", &fixture_key()), Err(PackError::Corrupt));
    // The listing names another version than the signed manifest.
    let s = source_with(&[entry(&zip, "2.0.0")], &zip, "2.0.0");
    assert_eq!(install_from_source(&dir.root(), &s, "dummy-pack", &fixture_key()), Err(PackError::ManifestInvalid));
    // Right hash, but not signed with our key (a repackaged pack).
    let (m, files) = good();
    let forged = zip_of(&m, &files);
    let mut forged_entry = entry(&forged, "1.0.0");
    forged_entry.pack_id = "acme-pack".into();
    let s = Fixtures { files: Mutex::new(vec![
        (INDEX_NAME.into(), Ok(serde_json::to_vec(&json!({ "schema": 1, "packs": [forged_entry] })).unwrap())),
        ("acme-pack-1.0.0.zip".into(), Ok(forged)),
    ]) };
    assert_eq!(install_from_source(&dir.root(), &s, "acme-pack", &fixture_key()), Err(PackError::SignatureInvalid));
    // Listing with an unknown field, a bad pack id or a missing file; server errors.
    let bad_index = |value: Value| Fixtures { files: Mutex::new(vec![(INDEX_NAME.into(), Ok(serde_json::to_vec(&value).unwrap()))]) };
    assert_eq!(available_packs(&bad_index(json!({ "schema": 1, "packs": [], "x": 1 }))), Err(PackError::ManifestInvalid));
    assert_eq!(available_packs(&bad_index(json!({ "schema": 2, "packs": [] }))), Err(PackError::ManifestInvalid));
    let mut evil = entry(&zip, "1.0.0");
    evil.pack_id = "../evil".into();
    assert_eq!(available_packs(&bad_index(json!({ "schema": 1, "packs": [evil] }))), Err(PackError::ManifestInvalid));
    assert_eq!(available_packs(&Fixtures { files: Mutex::new(vec![]) }), Err(PackError::NotPublished));
    assert_eq!(available_packs(&Fixtures { files: Mutex::new(vec![(INDEX_NAME.into(), Err(503))]) }), Err(PackError::Download(Some(503))));
    let missing_zip = Fixtures { files: Mutex::new(vec![(INDEX_NAME.into(), Ok(serde_json::to_vec(&json!({ "schema": 1, "packs": [entry(&zip, "1.0.0")] })).unwrap()))]) };
    assert_eq!(install_from_source(&dir.root(), &missing_zip, "dummy-pack", &fixture_key()), Err(PackError::NotPublished));
    assert!(entries(&dir.root()).is_empty());
}

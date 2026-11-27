use super::*;

const PLATFORM: &str = "linux-x86_64";

#[test]
fn the_engine_that_ships_with_the_app_is_found_next_to_the_executable_but_an_empty_placeholder_is_not(
) {
    let dir = std::env::temp_dir().join(format!("mfk-bundled-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let name = binary_name(PLATFORM);
    assert_eq!(
        bundled_engine_path(&dir, PLATFORM),
        Err(AddonError::NotInstalled)
    );
    std::fs::write(dir.join(name), b"").unwrap();
    assert_eq!(
        bundled_engine_path(&dir, PLATFORM),
        Err(AddonError::NotInstalled),
        "a placeholder counts as missing"
    );
    std::fs::write(dir.join(name), b"program").unwrap();
    assert_eq!(bundled_engine_path(&dir, PLATFORM), Ok(dir.join(name)));
    let _ = std::fs::remove_dir_all(&dir);
}

//! Runs the `owc-site` binary with a manifest that lists two namespaces.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("owc-{name}-{}", std::process::id()))
}

fn write_json(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn copies_json_and_writes_pages_for_every_namespace() {
    let root = temp_dir("site-two-namespaces");
    fs::remove_dir_all(&root).ok();

    let data = root.join("data");
    let out = root.join("out");
    let public = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/public");

    write_json(
        &data,
        "manifest.json",
        r#"{
  "dataset_name": "OWC test",
  "dataset_version": "0.1.0",
  "schema_version": "0.1.0",
  "format_version": 1,
  "namespaces": {
    "css": { "property_count": 0, "type_count": 0, "function_count": 0 },
    "js": { "property_count": 0, "type_count": 0, "function_count": 0 }
  }
}
"#,
    );
    write_json(&data, "css/properties.json", "[]\n");
    write_json(&data, "css/types.json", "[]\n");
    write_json(&data, "css/functions.json", "[]\n");
    write_json(&data, "js/properties.json", "[]\n");
    write_json(&data, "js/types.json", "[]\n");
    write_json(&data, "js/functions.json", "[]\n");

    let output = Command::new(env!("CARGO_BIN_EXE_owc-site"))
        .arg("--data")
        .arg(&data)
        .arg("--public")
        .arg(&public)
        .arg("--out")
        .arg(&out)
        .arg("--base")
        .arg("/owc")
        .output()
        .expect("owc-site must run");

    assert!(
        output.status.success(),
        "owc-site failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    for file in [
        "data/manifest.json",
        "data/css/properties.json",
        "data/css/types.json",
        "data/css/functions.json",
        "data/js/properties.json",
        "data/js/types.json",
        "data/js/functions.json",
        "css/index.html",
        "css/properties/index.html",
        "css/functions/index.html",
        "js/index.html",
        "js/functions/index.html",
    ] {
        assert!(out.join(file).is_file(), "missing {file}");
    }

    let home = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(home.contains(r#"href="/owc/css/""#), "{home}");
    assert!(home.contains(r#"href="/owc/js/""#), "{home}");

    let overview = fs::read_to_string(out.join("css/index.html")).unwrap();
    assert!(
        overview.contains(r#"href="/owc/css/properties/""#),
        "{overview}"
    );
    assert!(overview.contains(r#"href="/owc/css/types/""#), "{overview}");
    assert!(
        overview.contains(r#"href="/owc/css/functions/""#),
        "{overview}"
    );

    let css_page = fs::read_to_string(out.join("css/properties/index.html")).unwrap();
    assert!(css_page.contains(r#"href="/owc/js/""#), "{css_page}");
    assert!(css_page.contains("site-sidebar"), "{css_page}");
    assert!(css_page.contains(r#"href="/owc/css/""#), "{css_page}");
    assert!(
        css_page.contains(r#"class="current" aria-current="page" href="/owc/css/properties/""#),
        "{css_page}"
    );

    fs::remove_dir_all(&root).ok();
}

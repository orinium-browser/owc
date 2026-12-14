mod support;

use owc_core::SupportStatus;
use owc_dataset::{Dataset, Error, Loader, MANIFEST_FILE, render};
use support::*;

fn css(dataset: &Dataset) -> &owc_core::Namespace {
    dataset
        .namespace("css")
        .expect("the css namespace must exist")
}

#[test]
fn reads_every_namespace_and_writes_its_files() {
    let fixture = Fixture::new(
        "two-namespaces",
        &[
            ("css/properties/display.toml", DISPLAY),
            ("js/types/property-itself.toml", PROPERTY_ITSELF),
            ("js/types/type-itself.toml", TYPE_ITSELF),
            ("js/properties/promise.toml", PROMISE),
        ],
    );
    let dataset = fixture.load().expect("fixture must load");

    let names: Vec<&str> = dataset
        .namespaces
        .iter()
        .map(|namespace| namespace.name.as_str())
        .collect();
    assert_eq!(names, ["css", "js"]);
    assert_eq!(dataset.property_count(), 2);

    let output = render(&dataset).expect("render must succeed");
    for file in [
        "css/properties.json",
        "css/types.json",
        "js/properties.json",
        "js/types.json",
        MANIFEST_FILE,
    ] {
        assert!(output.get(file).is_some(), "missing {file}");
    }

    let manifest: serde_json::Value =
        serde_json::from_str(output.get(MANIFEST_FILE).unwrap()).expect("valid JSON");
    assert_eq!(manifest["namespaces"]["css"]["property_count"], 1);
    assert_eq!(manifest["namespaces"]["js"]["property_count"], 1);

    let dir = std::env::temp_dir().join(format!("owc-two-namespaces-out-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    output.write(&dir).expect("write must succeed");
    for file in [
        "css/properties.json",
        "css/types.json",
        "js/properties.json",
        "js/types.json",
    ] {
        assert!(dir.join(file).is_file(), "missing {file}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn parses_property_toml() {
    let fixture = Fixture::new(
        "valid",
        &[
            ("css/properties/display.toml", DISPLAY),
            ("css/properties/position.toml", POSITION),
        ],
    );
    let dataset = fixture.load().expect("fixture must load");

    assert_eq!(dataset.metadata.version, "0.0.1");
    assert_eq!(dataset.metadata.schema_version, "0.1.0");
    assert_eq!(dataset.namespaces.len(), 1);
    assert_eq!(css(&dataset).properties.len(), 2);
    assert_eq!(css(&dataset).properties[0].name, "display");
    assert_eq!(css(&dataset).properties[0].categories, ["layout"]);
    assert_eq!(
        css(&dataset).properties[0].specifications[0].url,
        "https://www.w3.org/TR/css-display-3/"
    );
}

#[test]
fn sample_dataset_is_valid() {
    let dataset = Loader::new(repo_data())
        .with_schema(schema())
        .load()
        .expect("sample dataset must load");

    let namespace = css(&dataset);
    let names: Vec<&str> = namespace
        .properties
        .iter()
        .map(|property| property.name.as_str())
        .collect();
    assert_eq!(names, ["color", "display", "gap", "position"]);
    assert_eq!(namespace.types.len(), 11);
    assert_eq!(namespace.properties[0].types, ["color"]);
    assert_eq!(namespace.types[0].syntax, "<color>");

    let display = namespace
        .properties
        .iter()
        .find(|property| property.name == "display")
        .expect("display must exist");
    assert_eq!(display.values.len(), 32);
    assert_eq!(display.values[0].syntax, "none");
    assert_eq!(display.values[0].value_type, "display-box");
    assert_eq!(display.values[7].value_type, "display-listitem");
    assert!(display.types.is_empty());
}

#[test]
fn property_status_comes_from_the_property_itself_value() {
    let fixture = Fixture::new(
        "derived-values",
        &[
            ("css/properties/display.toml", DISPLAY_DERIVED_VALUES),
            ("css/types/display-outside.toml", DISPLAY_OUTSIDE),
        ],
    );
    let dataset = fixture.load().expect("fixture must load");

    // One value is not yet implemented, but the value that stands for the
    // property says supported, so the property is supported.
    assert_eq!(
        css(&dataset).properties[0].orinium.support,
        SupportStatus::Supported
    );
}

#[test]
fn type_status_does_not_change_the_property_status() {
    let fixture = Fixture::new(
        "derived-support",
        &[
            ("css/properties/display.toml", DISPLAY_DERIVED_SUPPORT),
            ("css/types/first.toml", FIRST_TYPE),
            ("css/types/second.toml", SECOND_TYPE),
        ],
    );
    let dataset = fixture.load().expect("fixture must load");

    // One referenced type is partial, but the property status comes from the
    // property-itself value only.
    assert_eq!(
        css(&dataset).properties[0].orinium.support,
        SupportStatus::Supported
    );
}

#[test]
fn rejects_missing_required_field() {
    let fixture = Fixture::new(
        "invalid",
        &[("css/properties/display.toml", DISPLAY_NO_DESCRIPTION)],
    );
    let error = fixture.load().expect_err("fixture must fail");
    let message = error.to_string();

    assert!(message.contains("display.toml"), "{message}");
    assert!(message.contains("description"), "{message}");
}

#[test]
fn rejects_duplicate_property_names() {
    let fixture = Fixture::new(
        "duplicate",
        &[
            ("css/properties/display.toml", DISPLAY),
            ("css/properties/second.toml", DISPLAY),
        ],
    );
    let error = fixture.load().expect_err("fixture must fail");

    match error {
        Error::Duplicate { name, other, .. } => {
            assert_eq!(name, "display");
            assert!(other.ends_with("display.toml"));
        }
        other => panic!("expected a duplicate error, got: {other}"),
    }
}

#[test]
fn rejects_invalid_metadata_version() {
    let fixture = Fixture::new("bad-metadata", &[("metadata/dataset.toml", BAD_METADATA)]);
    let error = fixture.load().expect_err("fixture must fail");
    let message = error.to_string();

    assert!(message.contains("dataset.toml"), "{message}");
    assert!(message.contains("version"), "{message}");
    assert!(message.contains("0.1.0"), "{message}");
}

#[test]
fn parses_partial_reason() {
    let fixture = Fixture::new(
        "reason",
        &[
            ("css/properties/display.toml", DISPLAY_REASON),
            ("css/types/display-outside.toml", DISPLAY_OUTSIDE),
            ("css/types/display-inside.toml", DISPLAY_INSIDE),
        ],
    );
    let dataset = fixture.load().expect("fixture must load");

    assert_eq!(
        css(&dataset).properties[0].orinium.support,
        SupportStatus::Supported
    );
    assert_eq!(
        css(&dataset).properties[0].values[1].reason.as_deref(),
        Some("Grid layout is not implemented yet.")
    );
}

#[test]
fn rejects_reason_without_partial_support() {
    let fixture = Fixture::new(
        "reason-invalid",
        &[
            ("css/properties/display.toml", DISPLAY_REASON_INVALID),
            ("css/types/display-outside.toml", DISPLAY_OUTSIDE),
        ],
    );
    let error = fixture.load().expect_err("fixture must fail");
    let message = error.to_string();

    assert!(message.contains("values[0].reason"), "{message}");
    assert!(message.contains("partial"), "{message}");
}

#[test]
fn rejects_unknown_value_type() {
    let fixture = Fixture::new(
        "unknown-value-type",
        &[("css/properties/display.toml", DISPLAY_UNKNOWN_VALUE_TYPE)],
    );
    let error = fixture.load().expect_err("fixture must fail");
    let message = error.to_string();

    assert!(message.contains("values[0].type"), "{message}");
    assert!(message.contains("unknown type \"nope\""), "{message}");
}

#[test]
fn rejects_unknown_type_reference() {
    let fixture = Fixture::new(
        "unknown-type",
        &[("css/properties/display.toml", DISPLAY_UNKNOWN_TYPE_REF)],
    );
    let error = fixture.load().expect_err("fixture must fail");
    let message = error.to_string();

    assert!(message.contains("display.toml"), "{message}");
    assert!(message.contains("types[0]"), "{message}");
    assert!(message.contains("unknown type \"nope\""), "{message}");
}

fn assert_property_orinium_rejected(error: &Error) {
    let message = error.to_string();

    assert!(message.contains("display.toml"), "{message}");
    assert!(message.contains("orinium"), "{message}");
    assert!(message.contains("must not set this table"), "{message}");
}

#[test]
fn rejects_property_orinium() {
    let fixture = Fixture::new(
        "property-orinium",
        &[("css/properties/display.toml", DISPLAY_ORINIUM)],
    );

    let error = fixture
        .load_without_schema()
        .expect_err("fixture must fail without a schema");
    assert_property_orinium_rejected(&error);

    let error = fixture.load().expect_err("fixture must fail with a schema");
    assert_property_orinium_rejected(&error);
}

#[test]
fn rejects_unknown_fields() {
    let fixture = Fixture::new(
        "unknown-field",
        &[("css/properties/display.toml", DISPLAY_UNKNOWN_FIELD)],
    );
    let error = fixture.load().expect_err("fixture must fail");
    let message = error.to_string();

    assert!(message.contains("display.toml"), "{message}");
    assert!(message.contains("alias"), "{message}");
}

#[test]
fn generates_deterministic_json() {
    let dataset = Loader::new(repo_data())
        .with_schema(schema())
        .load()
        .expect("sample dataset must load");

    let first = render(&dataset).expect("render must succeed");
    let second = render(&dataset).expect("render must succeed");

    assert_eq!(first.files(), second.files());
    let properties_file = css(&dataset).properties_file();
    assert!(
        first
            .get(&properties_file)
            .is_some_and(|text| text.ends_with("]\n"))
    );
}

#[test]
fn generated_json_has_sorted_records_and_manifest() {
    let dataset = Loader::new(repo_data())
        .with_schema(schema())
        .load()
        .expect("sample dataset must load");
    let output = render(&dataset).expect("render must succeed");

    let properties_file = css(&dataset).properties_file();
    let properties: serde_json::Value =
        serde_json::from_str(output.get(&properties_file).unwrap()).expect("valid JSON");
    let records = properties.as_array().expect("array of records");
    let names: Vec<&str> = records
        .iter()
        .map(|record| record["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["color", "display", "gap", "position"]);
    assert_eq!(
        records[0]["specifications"][0]["name"],
        "CSS Color Module Level 4"
    );
    assert_eq!(records[0]["types"][0], "color");
    assert_eq!(records[0]["orinium"]["support"], "supported");

    let types_file = css(&dataset).types_file();
    let types: serde_json::Value =
        serde_json::from_str(output.get(&types_file).unwrap()).expect("valid JSON");
    assert_eq!(types[0]["syntax"], "<color>");

    let manifest: serde_json::Value =
        serde_json::from_str(output.get(MANIFEST_FILE).unwrap()).expect("valid JSON");
    assert_eq!(manifest["namespaces"]["css"]["property_count"], 4);
    assert_eq!(manifest["namespaces"]["css"]["type_count"], 11);
    assert_eq!(manifest["dataset_version"], dataset.metadata.version);
    assert_eq!(manifest["schema_version"], dataset.metadata.schema_version);
    assert_eq!(
        manifest["format_version"],
        owc_core::FORMAT_VERSION,
        "format version must come from owc-core"
    );
}

#[test]
fn accepts_optional_rev() {
    let fixture = Fixture::new(
        "rev",
        &[
            (
                "css/properties/display.toml",
                r#"name = "display"
description = "Specifies the display behavior of an element."
rev = "abc123"

categories = ["layout"]

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#,
            ),
            (
                "css/types/display-outside.toml",
                r#"name = "display-outside"
kind = "type"
description = "Outer display type."
syntax = "<display-outside>"
rev = "def456"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"

[[values]]
syntax = "display-outside"
support = "supported"
type = "type-itself"
"#,
            ),
        ],
    );
    let dataset = fixture.load().expect("fixture must load");
    let css = css(&dataset);
    assert_eq!(css.properties[0].rev.as_deref(), Some("abc123"));
    assert_eq!(
        css.types
            .iter()
            .find(|t| t.name == "display-outside")
            .unwrap()
            .rev
            .as_deref(),
        Some("def456")
    );
}

#[test]
fn writes_output_files() {
    let fixture = Fixture::new(
        "output",
        &[
            ("css/properties/display.toml", DISPLAY),
            ("css/properties/position.toml", POSITION),
        ],
    );
    let dataset = fixture.load().expect("fixture must load");
    let output = render(&dataset).expect("render must succeed");

    let dir = std::env::temp_dir().join(format!("owc-test-{}", std::process::id()));
    output.write(&dir).expect("write must succeed");

    let written = std::fs::read_to_string(dir.join(css(&dataset).properties_file()))
        .expect("file must exist");
    assert!(written.contains("\"display\""));
    std::fs::remove_dir_all(&dir).ok();
}

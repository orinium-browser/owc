//! Test datasets, written to a temporary directory when a test starts.
//!
//! The TOML below is shared by the tests, so a test only writes the files
//! that it needs to change.

use std::fs;
use std::path::{Path, PathBuf};

use owc_dataset::{Dataset, Error, Loader};

pub fn schema() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema/css/property.schema.json")
}

pub fn repo_data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

/// A dataset in a temporary directory. The directory goes away when the test
/// ends.
pub struct Fixture(PathBuf);

impl Fixture {
    /// Write a dataset. Every fixture starts with [`METADATA`] and
    /// [`PROPERTY_ITSELF`]; `files` adds or replaces files.
    pub fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("owc-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();

        let mut all = vec![
            ("metadata/dataset.toml", METADATA),
            ("css/types/property-itself.toml", PROPERTY_ITSELF),
            ("css/types/type-itself.toml", TYPE_ITSELF),
        ];
        all.extend_from_slice(files);

        for (path, text) in all {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        Self(dir)
    }

    /// Load the fixture and check it against the schema.
    pub fn load(&self) -> Result<Dataset, Error> {
        Loader::new(&self.0).with_schema(schema()).load()
    }

    /// Load the fixture without a schema.
    pub fn load_without_schema(&self) -> Result<Dataset, Error> {
        Loader::new(&self.0).load()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

pub const METADATA: &str = r#"name = "OWC test dataset"
version = "0.0.1"
schema_version = "0.1.0"
description = "Dataset used by the owc-dataset tests."
"#;

pub const BAD_METADATA: &str = r#"name = "OWC bad metadata dataset"
version = "1"
schema_version = "0.1.0"
description = "Dataset used to test metadata validation."
"#;

pub const PROPERTY_ITSELF: &str = r#"name = "property-itself"
kind = "type"
description = "The property itself, not one of its values."
syntax = "<property>"

[[specifications]]
name = "CSS Values and Units Module Level 4"
url = "https://www.w3.org/TR/css-values-4/"

[[values]]
syntax = "property-itself"
support = "unknown"
type = "type-itself"
"#;

pub const TYPE_ITSELF: &str = r#"name = "type-itself"
kind = "type"
description = "The type itself."
syntax = "<type>"

[[specifications]]
name = "CSS Values and Units Module Level 4"
url = "https://www.w3.org/TR/css-values-4/"

[[values]]
syntax = "type-itself"
support = "unknown"
type = "type-itself"
"#;

pub const DISPLAY: &str = r#"name = "display"
description = "Specifies the display behavior of an element."

categories = ["layout"]

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#;

pub const POSITION: &str = r#"name = "position"
description = "Specifies how an element is positioned."

categories = ["layout", "positioning"]

[[values]]
syntax = "position"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Positioned Layout Module Level 3"
url = "https://www.w3.org/TR/css-position-3/"
"#;

pub const DISPLAY_NO_DESCRIPTION: &str = r#"name = "display"

categories = ["layout"]

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#;

pub const DISPLAY_REASON: &str = r#"name = "display"
description = "Specifies the display behavior of an element."

categories = ["layout"]

[[values]]
syntax = "block"
support = "supported"
type = "display-outside"

[[values]]
syntax = "grid"
support = "partial"
reason = "Grid layout is not implemented yet."
type = "display-inside"

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#;

pub const DISPLAY_REASON_INVALID: &str = r#"name = "display"
description = "Specifies the display behavior of an element."

categories = ["layout"]

[[values]]
syntax = "block"
support = "supported"
reason = "This reason is not allowed."
type = "display-outside"

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#;

pub const DISPLAY_DERIVED_VALUES: &str = r#"name = "display"
description = "Specifies the display behavior of an element."

categories = ["layout"]

[[values]]
syntax = "block"
support = "supported"
type = "display-outside"

[[values]]
syntax = "inline"
support = "not-yet"
type = "display-outside"

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#;

pub const DISPLAY_DERIVED_SUPPORT: &str = r#"name = "display"
description = "Specifies the display behavior of an element."

categories = ["layout"]
types = ["first", "second"]

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#;

pub const DISPLAY_UNKNOWN_TYPE_REF: &str = r#"name = "display"
description = "Specifies the display behavior of an element."

categories = ["layout"]
types = ["nope"]

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#;

pub const DISPLAY_UNKNOWN_VALUE_TYPE: &str = r#"name = "display"
description = "Specifies the display behavior of an element."

categories = ["layout"]

[[values]]
syntax = "block"
support = "supported"
type = "nope"

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#;

pub const DISPLAY_UNKNOWN_FIELD: &str = r#"name = "display"
description = "Specifies the display behavior of an element."
alias = "box-display"

categories = ["layout"]

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#;

pub const DISPLAY_ORINIUM: &str = r#"name = "display"
description = "Specifies the display behavior of an element."

categories = ["layout"]

[orinium]
support = "supported"

[[values]]
syntax = "display"
support = "supported"
type = "property-itself"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
"#;

pub const DISPLAY_OUTSIDE: &str = r#"name = "display-outside"
kind = "type"
description = "The outer display type."
syntax = "<display-outside>"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"

[[values]]
syntax = "display-outside"
support = "supported"
type = "type-itself"
"#;

pub const DISPLAY_INSIDE: &str = r#"name = "display-inside"
kind = "type"
description = "The inner display type."
syntax = "<display-inside>"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"

[[values]]
syntax = "display-inside"
support = "supported"
type = "type-itself"
"#;

pub const FIRST_TYPE: &str = r#"name = "first"
kind = "type"
description = "A supported type."
syntax = "<first>"

[[specifications]]
name = "CSS Values and Units Module Level 4"
url = "https://www.w3.org/TR/css-values-4/"

[[values]]
syntax = "first"
support = "supported"
type = "type-itself"
"#;

pub const SECOND_TYPE: &str = r#"name = "second"
kind = "type"
description = "A partly supported type."
syntax = "<second>"

[[specifications]]
name = "CSS Values and Units Module Level 4"
url = "https://www.w3.org/TR/css-values-4/"

[[values]]
syntax = "second"
support = "supported"
type = "type-itself"
"#;

pub const PROMISE: &str = r#"name = "promise"
description = "The Promise constructor."

categories = ["async"]

[[values]]
syntax = "promise"
support = "supported"
type = "property-itself"

[[specifications]]
name = "ECMAScript Language Specification"
url = "https://tc39.es/ecma262/"
"#;

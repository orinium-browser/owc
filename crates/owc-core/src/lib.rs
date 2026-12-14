//! Domain types shared by the OWC dataset crates.
//!
//! The types in this crate describe the dataset exactly as it is written to
//! TOML by hand and as it is generated to JSON for the website.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Version of the generated JSON format, independent from the dataset and
/// schema versions.
pub const FORMAT_VERSION: u32 = 1;

/// Type name that marks the value which stands for the property itself.
///
/// The status of that value is the status of the property. The value is not
/// listed in the support table, and the type has no page of its own.
pub const PROPERTY_ITSELF_TYPE: &str = "property-itself";

/// Type name that marks the value which stands for the type itself.
///
/// The status of that value is the status of the type.
pub const TYPE_ITSELF_TYPE: &str = "type-itself";

/// Type name that marks the value which stands for the function itself.
///
/// The status of that value is the status of the function.
pub const FUNCTION_ITSELF_TYPE: &str = "function-itself";

/// File name of the generated manifest, at the root of the output.
pub const MANIFEST_FILE_NAME: &str = "manifest.json";

/// Kind of a dataset record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A CSS property, for example `display`.
    Property,
    /// A CSS value type, for example `<color>`.
    Type,
    /// A CSS function, for example `rgb()`.
    Function,
}

impl Kind {
    /// The value that is written in TOML files.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Property => "property",
            Self::Type => "type",
            Self::Function => "function",
        }
    }
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether Orinium supports a record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SupportStatus {
    /// Support was not checked yet.
    #[default]
    Unknown,
    /// Orinium supports the record.
    Supported,
    /// Orinium supports the record only in part.
    Partial,
    /// Orinium does not support the record yet.
    NotYet,
    /// Orinium does not support the record.
    Unsupported,
}

impl SupportStatus {
    /// The value that is written in TOML and JSON.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Supported => "supported",
            Self::Partial => "partial",
            Self::NotYet => "not-yet",
            Self::Unsupported => "unsupported",
        }
    }

    /// Combine the statuses of the parts of a record.
    ///
    /// `None` means the record has no parts, so its own status stays in use.
    pub fn combine(statuses: &[SupportStatus]) -> Option<SupportStatus> {
        if statuses.is_empty() {
            return None;
        }
        if statuses.contains(&SupportStatus::Unknown) {
            return Some(SupportStatus::Unknown);
        }
        if statuses
            .iter()
            .all(|status| *status == SupportStatus::Supported)
        {
            return Some(SupportStatus::Supported);
        }
        if statuses
            .iter()
            .any(|status| matches!(status, SupportStatus::Supported | SupportStatus::Partial))
        {
            return Some(SupportStatus::Partial);
        }
        if statuses.contains(&SupportStatus::Unsupported) {
            return Some(SupportStatus::Unsupported);
        }
        Some(SupportStatus::NotYet)
    }

    /// Short label for the website.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Supported => "Supported",
            Self::Partial => "Partial support",
            Self::NotYet => "Not yet",
            Self::Unsupported => "Not supported",
        }
    }
}

impl std::fmt::Display for SupportStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Orinium implementation status for a record.
///
/// This is kept apart from the CSS specification references: a specification
/// says what the property means, and this says whether Orinium implements it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OriniumSupport {
    /// Support level in Orinium.
    #[serde(default)]
    pub support: SupportStatus,
}

impl OriniumSupport {
    /// Support record for a given status.
    pub const fn new(support: SupportStatus) -> Self {
        Self { support }
    }
}

/// A reference to a CSS specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Specification {
    /// Title of the specification.
    pub name: String,
    /// URL of the specification.
    pub url: String,
}

/// One value of a property, for example `block flow` of `display`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropertyValue {
    /// The value as written after the property name, for example `block flow`.
    pub syntax: String,
    /// Orinium implementation status of this value.
    #[serde(default)]
    pub support: SupportStatus,
    /// Why the value is only partly supported. Allowed only with `partial`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Name of the value type that this value belongs to, for example
    /// `display-legacy`. The name must match a file in `data/css/types/`.
    #[serde(rename = "type")]
    pub value_type: String,
}

/// One CSS property definition.
///
/// Field order is the order used in the generated JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Property {
    /// CSS property name, for example `display`.
    pub name: String,
    /// Short description of the property.
    pub description: String,
    /// Categories that the property belongs to.
    #[serde(default)]
    pub categories: Vec<String>,
    /// Values that the property accepts.
    #[serde(default)]
    pub values: Vec<PropertyValue>,
    /// Names of the value types that the property accepts.
    #[serde(default)]
    pub types: Vec<String>,
    /// Value types defined inline in this property file, for types that have
    /// no dedicated file in `data/css/types/`. Inline types are merged into
    /// the namespace's type list and can be referenced by `types` and value
    /// `type` fields.
    #[serde(default)]
    pub inline_types: Vec<CssType>,
    /// Specifications that define the property.
    #[serde(default)]
    pub specifications: Vec<Specification>,
    /// Revision of the last confirmation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// Orinium implementation status.
    ///
    /// Property files do not write this field: the schema rejects it, and the
    /// loader overwrites it. It is the combined status of the values and type
    /// references, or `unknown` when the property has neither.
    #[serde(default)]
    pub orinium: OriniumSupport,
}

/// One CSS value type, for example `<color>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CssType {
    /// Type name without angle brackets, for example `color`.
    pub name: String,
    /// Record kind. Always `type`.
    pub kind: Kind,
    /// Short description of the type.
    pub description: String,
    /// The type as it is written in CSS syntax, for example `<color>`.
    pub syntax: String,
    /// Values that the type accepts.
    #[serde(default)]
    pub values: Vec<PropertyValue>,
    /// Specifications that define the type.
    #[serde(default)]
    pub specifications: Vec<Specification>,
    /// Revision of the last confirmation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// Orinium implementation status.
    ///
    /// Type files do not write this field: the schema rejects it, and the
    /// loader overwrites it. It is the status of the `type-itself` value.
    #[serde(default)]
    pub orinium: OriniumSupport,
}

/// One CSS function, for example `rgb()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Function {
    /// Function name without parentheses, for example `rgb`.
    pub name: String,
    /// Record kind. Always `function`.
    pub kind: Kind,
    /// Short description of the function.
    pub description: String,
    /// The function as it is written in CSS syntax, for example `rgb()`.
    pub syntax: String,
    /// Argument values of the function.
    #[serde(default)]
    pub values: Vec<PropertyValue>,
    /// Specifications that define the function.
    #[serde(default)]
    pub specifications: Vec<Specification>,
    /// Revision of the last confirmation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// Orinium implementation status.
    ///
    /// Function files do not write this field: the schema rejects it, and the
    /// loader overwrites it. It is the status of the `function-itself` value.
    #[serde(default)]
    pub orinium: OriniumSupport,
}

/// Records of one namespace, for example `css`.
///
/// The namespace name is also the data directory and the URL segment, so the
/// paths of its generated files come from the name alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Namespace {
    /// Namespace name, for example `css`.
    pub name: String,
    /// Property records of the namespace.
    pub properties: Vec<Property>,
    /// Value type records of the namespace.
    pub types: Vec<CssType>,
    /// Function records of the namespace.
    pub functions: Vec<Function>,
}

impl Namespace {
    /// Build a namespace from its name and records.
    pub fn new(
        name: impl Into<String>,
        properties: Vec<Property>,
        types: Vec<CssType>,
        functions: Vec<Function>,
    ) -> Self {
        Self {
            name: name.into(),
            properties,
            types,
            functions,
        }
    }

    /// Generated property file, relative to the output directory.
    pub fn properties_file(&self) -> String {
        format!("{}/properties.json", self.name)
    }

    /// Generated type file, relative to the output directory.
    pub fn types_file(&self) -> String {
        format!("{}/types.json", self.name)
    }

    /// Generated function file, relative to the output directory.
    pub fn functions_file(&self) -> String {
        format!("{}/functions.json", self.name)
    }

    /// Record counts for the manifest.
    pub fn counts(&self) -> NamespaceCounts {
        NamespaceCounts {
            property_count: self.properties.len(),
            type_count: self.types.len(),
            function_count: self.functions.len(),
        }
    }
}

/// Dataset-wide metadata from `data/metadata/dataset.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasetMetadata {
    /// Human readable dataset name.
    pub name: String,
    /// Version of the dataset content.
    pub version: String,
    /// Version of the dataset format, tracked separately from `version`.
    pub schema_version: String,
    /// Short description of the dataset.
    pub description: String,
}

/// Record counts for one namespace.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamespaceCounts {
    /// Number of property records in the namespace.
    pub property_count: usize,
    /// Number of type records in the namespace.
    pub type_count: usize,
    /// Number of function records in the namespace.
    pub function_count: usize,
}

/// Contents of `manifest.json`, generated at the root of the output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Human readable dataset name.
    pub dataset_name: String,
    /// Version of the dataset content.
    pub dataset_version: String,
    /// Version of the dataset format.
    pub schema_version: String,
    /// Version of the generated JSON layout.
    pub format_version: u32,
    /// Record counts, keyed by namespace such as `css`.
    pub namespaces: BTreeMap<String, NamespaceCounts>,
}

impl Manifest {
    /// Build a manifest from dataset metadata and namespace counts.
    pub fn new(metadata: &DatasetMetadata, namespaces: BTreeMap<String, NamespaceCounts>) -> Self {
        Self {
            dataset_name: metadata.name.clone(),
            dataset_version: metadata.version.clone(),
            schema_version: metadata.schema_version.clone(),
            format_version: FORMAT_VERSION,
            namespaces,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combines_support_statuses() {
        assert_eq!(SupportStatus::combine(&[]), None);
        assert_eq!(
            SupportStatus::combine(&[SupportStatus::Supported, SupportStatus::Supported]),
            Some(SupportStatus::Supported)
        );
        assert_eq!(
            SupportStatus::combine(&[SupportStatus::Supported, SupportStatus::Partial]),
            Some(SupportStatus::Partial)
        );
        assert_eq!(
            SupportStatus::combine(&[SupportStatus::NotYet, SupportStatus::Supported]),
            Some(SupportStatus::Partial)
        );
        assert_eq!(
            SupportStatus::combine(&[SupportStatus::Unsupported, SupportStatus::NotYet]),
            Some(SupportStatus::Unsupported)
        );
        assert_eq!(
            SupportStatus::combine(&[SupportStatus::Unknown, SupportStatus::Supported]),
            Some(SupportStatus::Unknown)
        );
    }
}

//! Loads property and type definitions from TOML files.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use jsonschema::Validator;
use owc_core::{
    CssType, DatasetMetadata, Function, Kind, Namespace, Property, Specification, SupportStatus,
};
use serde::de::DeserializeOwned;

use crate::error::{Error, Result};

/// A validated dataset.
#[derive(Debug, Clone)]
pub struct Dataset {
    /// Dataset-wide metadata.
    pub metadata: DatasetMetadata,
    /// Validated namespaces, in directory name order.
    pub namespaces: Vec<Namespace>,
}

impl Dataset {
    /// One namespace by name.
    pub fn namespace(&self, name: &str) -> Option<&Namespace> {
        self.namespaces
            .iter()
            .find(|namespace| namespace.name == name)
    }

    /// Number of property records in all namespaces.
    pub fn property_count(&self) -> usize {
        self.namespaces
            .iter()
            .map(|namespace| namespace.properties.len())
            .sum()
    }

    /// Number of type records in all namespaces.
    pub fn type_count(&self) -> usize {
        self.namespaces
            .iter()
            .map(|namespace| namespace.types.len())
            .sum()
    }

    /// Number of function records in all namespaces.
    pub fn function_count(&self) -> usize {
        self.namespaces
            .iter()
            .map(|namespace| namespace.functions.len())
            .sum()
    }
}

/// Reads the OWC dataset from a data directory.
///
/// The directory holds `metadata/dataset.toml` and one directory per namespace,
/// for example `css/properties/*.toml` and `css/types/*.toml`. A namespace is a
/// directory with a `properties/` directory; the type directory is optional.
#[derive(Debug, Clone)]
pub struct Loader {
    data_dir: PathBuf,
    schema_path: Option<PathBuf>,
}

/// Compiled validators, one per record kind.
#[derive(Default)]
struct Schemas {
    property: Option<Validator>,
    ty: Option<Validator>,
    fn_: Option<Validator>,
}

impl Loader {
    /// Create a loader for a data directory.
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            schema_path: None,
        }
    }

    /// Validate the records against JSON Schemas next to `schema_path`.
    ///
    /// `type.schema.json` is used when it exists in the same directory.
    pub fn with_schema(mut self, schema_path: impl Into<PathBuf>) -> Self {
        self.schema_path = Some(schema_path.into());
        self
    }

    /// Load and validate the dataset.
    pub fn load(&self) -> Result<Dataset> {
        let metadata = self.load_metadata()?;
        let schemas = self.compile_schemas()?;
        let names = self.namespace_names()?;

        if names.is_empty() {
            return Err(Error::Invalid {
                path: self.data_dir.clone(),
                problems: vec![
                    "no namespace directory found (expected <name>/properties)".to_string(),
                ],
            });
        }

        let mut namespaces = Vec::with_capacity(names.len());
        for name in names {
            let mut types = self.load_types(&name, schemas.ty.as_ref())?;
            let mut all_type_names: Vec<String> =
                types.iter().map(|css_type| css_type.name.clone()).collect();

            // Pre-scan property files for inline type definitions, so their
            // names are available when validating property type references.
            let property_files = self.record_files(&name, "properties")?;
            for path in &property_files {
                let source = self.read(path, "read property file")?;
                let document: toml::Value = self.parse(&source, path)?;
                if let Some(inline_types) = document.get("inline_types") {
                    if let Some(arr) = inline_types.as_array() {
                        for item in arr {
                            if let Some(type_name) = item.get("name").and_then(|v| v.as_str()) {
                                all_type_names.push(type_name.to_string());
                            }
                        }
                    }
                }
            }

            let type_names: BTreeSet<&str> = all_type_names.iter().map(|s| s.as_str()).collect();

            let mut properties =
                self.load_properties(&name, schemas.property.as_ref(), &type_names)?;

            // A dedicated type file takes precedence over an inline type with
            // the same name. Drop those inline definitions so `inline_types`
            // only holds types that have no type file and no type page.
            let file_type_names: BTreeSet<String> =
                types.iter().map(|css_type| css_type.name.clone()).collect();
            for property in &mut properties {
                property
                    .inline_types
                    .retain(|css_type| !file_type_names.contains(&css_type.name));
            }

            // Merge the remaining inline types from properties into the
            // namespace type list.
            let mut inline_types: Vec<CssType> = Vec::new();
            for property in &properties {
                inline_types.extend(property.inline_types.clone());
            }
            inline_types.sort_by(|left, right| left.name.cmp(&right.name));
            inline_types.dedup_by(|left, right| left.name == right.name);
            types.extend(inline_types);
            types.sort_by(|left, right| left.name.cmp(&right.name));
            infer_property_values(&mut properties, &types);
            for property in &mut properties {
                derive_property_support(property);
            }
            for css_type in &mut types {
                derive_type_support(css_type);
            }

            let mut functions = self.load_functions(&name, schemas.fn_.as_ref(), &type_names)?;
            for function in &mut functions {
                derive_function_support(function);
            }
            namespaces.push(Namespace::new(name, properties, types, functions));
        }

        Ok(Dataset {
            metadata,
            namespaces,
        })
    }

    /// Namespace directories in the data directory, sorted by name. The
    /// metadata directory is not a namespace.
    fn namespace_names(&self) -> Result<Vec<String>> {
        let entries = fs::read_dir(&self.data_dir).map_err(|source| Error::Io {
            path: self.data_dir.clone(),
            action: "read data directory",
            source,
        })?;

        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|source| Error::Io {
                path: self.data_dir.clone(),
                action: "read data directory",
                source,
            })?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if name == "metadata" || name.starts_with('.') {
                continue;
            }
            if path.join("properties").is_dir() {
                names.push(name);
            }
        }
        names.sort();

        Ok(names)
    }

    fn load_metadata(&self) -> Result<DatasetMetadata> {
        let path = self.data_dir.join("metadata").join("dataset.toml");
        let source = self.read(&path, "read dataset metadata")?;
        let metadata: DatasetMetadata = self.parse(&source, &path)?;

        let mut problems = Vec::new();
        check_text(&mut problems, "name", &metadata.name);
        check_text(&mut problems, "description", &metadata.description);
        check_version(&mut problems, "version", &metadata.version);
        check_version(&mut problems, "schema_version", &metadata.schema_version);

        if problems.is_empty() {
            Ok(metadata)
        } else {
            Err(Error::Invalid { path, problems })
        }
    }

    fn compile_schemas(&self) -> Result<Schemas> {
        let Some(path) = &self.schema_path else {
            return Ok(Schemas::default());
        };
        let dir = path.parent().unwrap_or_else(|| Path::new("."));

        Ok(Schemas {
            property: Some(self.compile_schema(path)?),
            ty: self.compile_optional_schema(&dir.join("type.schema.json"))?,
            fn_: self.compile_optional_schema(&dir.join("function.schema.json"))?,
        })
    }

    fn compile_schema(&self, path: &Path) -> Result<Validator> {
        let source = self.read(path, "read schema")?;
        let schema: serde_json::Value =
            serde_json::from_str(&source).map_err(|error| Error::Schema {
                path: path.to_path_buf(),
                message: error.to_string(),
            })?;

        jsonschema::draft202012::options()
            .offline()
            .build(&schema)
            .map_err(|error| Error::Schema {
                path: path.to_path_buf(),
                message: error.to_string(),
            })
    }

    fn compile_optional_schema(&self, path: &Path) -> Result<Option<Validator>> {
        if path.is_file() {
            self.compile_schema(path).map(Some)
        } else {
            Ok(None)
        }
    }

    fn load_types(&self, namespace: &str, validator: Option<&Validator>) -> Result<Vec<CssType>> {
        let mut types = Vec::new();
        let mut seen: HashMap<String, PathBuf> = HashMap::new();
        let files = self.record_files(namespace, "types")?;

        for path in &files {
            let source = self.read(path, "read type file")?;
            let css_type = self.parse_type(&source, path, validator)?;

            if let Some(other) = seen.insert(css_type.name.clone(), path.clone()) {
                return Err(Error::Duplicate {
                    kind: "type",
                    path: path.clone(),
                    other,
                    name: css_type.name,
                });
            }

            let mut problems = Vec::new();
            check_type(&css_type, path, &mut problems);
            if !problems.is_empty() {
                return Err(Error::Invalid {
                    path: path.clone(),
                    problems,
                });
            }

            types.push(css_type);
        }

        // Type values may refer to other types in the same namespace.
        let type_names: BTreeSet<&str> = types
            .iter()
            .map(|css_type| css_type.name.as_str())
            .collect();
        for (css_type, path) in types.iter().zip(&files) {
            let mut problems = Vec::new();
            check_type_value_refs(css_type, &mut problems, &type_names);
            if !problems.is_empty() {
                return Err(Error::Invalid {
                    path: path.clone(),
                    problems,
                });
            }
        }

        Ok(types)
    }

    fn load_properties(
        &self,
        namespace: &str,
        validator: Option<&Validator>,
        type_names: &BTreeSet<&str>,
    ) -> Result<Vec<Property>> {
        let files = self.record_files(namespace, "properties")?;
        if files.is_empty() {
            return Err(Error::Invalid {
                path: self.data_dir.join(namespace).join("properties"),
                problems: vec!["no property files found (expected *.toml)".to_string()],
            });
        }

        let mut properties = Vec::with_capacity(files.len());
        let mut paths = Vec::with_capacity(files.len());
        let mut seen: HashMap<String, PathBuf> = HashMap::new();

        for path in files {
            let source = self.read(&path, "read property file")?;
            let property = self.parse_property(&source, &path, validator)?;

            // Check the name before the per-file rules so a repeated name is
            // reported as a duplicate, not as a name that differs from the
            // second file name.
            if let Some(other) = seen.insert(property.name.clone(), path.clone()) {
                return Err(Error::Duplicate {
                    kind: "property",
                    path,
                    other,
                    name: property.name,
                });
            }

            let mut problems = Vec::new();
            check_property(&property, &path, &mut problems, type_names);
            if !problems.is_empty() {
                return Err(Error::Invalid { path, problems });
            }

            properties.push(property);
            paths.push(path);
        }

        let property_names: BTreeSet<&str> = properties
            .iter()
            .map(|property| property.name.as_str())
            .collect();
        for (property, path) in properties.iter().zip(&paths) {
            let mut problems = Vec::new();
            for (index, longhand) in property.longhands.iter().enumerate() {
                if !property_names.contains(longhand.as_str()) {
                    problems.push(format!(
                        "longhands[{index}]: unknown property \"{longhand}\" (no property file in this namespace)"
                    ));
                }
            }
            if !problems.is_empty() {
                return Err(Error::Invalid {
                    path: path.clone(),
                    problems,
                });
            }
        }

        Ok(properties)
    }

    /// Read one function file. A `[orinium]` table is rejected, also when no
    /// schema is configured: the status is written as the `support` field.
    fn parse_function(
        &self,
        source: &str,
        path: &Path,
        validator: Option<&Validator>,
    ) -> Result<Function> {
        let mut document: toml::Value = self.parse(source, path)?;
        if document.get("orinium").is_some() {
            return Err(Error::Invalid {
                path: path.to_path_buf(),
                problems: vec![
                    "orinium: function files must not set this table; set the top-level \
                     support field instead"
                        .to_string(),
                ],
            });
        }
        self.check_schema(validator, &document, path)?;
        self.normalize(&mut document, path, Kind::Function)?;
        self.parse_value(document, path)
    }

    fn load_functions(
        &self,
        namespace: &str,
        validator: Option<&Validator>,
        type_names: &BTreeSet<&str>,
    ) -> Result<Vec<Function>> {
        let files = self.record_files(namespace, "functions")?;
        let mut functions = Vec::with_capacity(files.len());
        let mut seen: HashMap<String, PathBuf> = HashMap::new();

        for path in &files {
            let source = self.read(path, "read function file")?;
            let function = self.parse_function(&source, path, validator)?;

            if let Some(other) = seen.insert(function.name.clone(), path.clone()) {
                return Err(Error::Duplicate {
                    kind: "function",
                    path: path.clone(),
                    other,
                    name: function.name,
                });
            }

            let mut problems = Vec::new();
            check_function(&function, path, &mut problems);
            if !problems.is_empty() {
                return Err(Error::Invalid {
                    path: path.clone(),
                    problems,
                });
            }

            functions.push(function);
        }

        // Function argument types may refer to types in the same namespace.
        for (function, path) in functions.iter().zip(&files) {
            let mut problems = Vec::new();
            check_function_value_refs(function, &mut problems, type_names);
            if !problems.is_empty() {
                return Err(Error::Invalid {
                    path: path.clone(),
                    problems,
                });
            }
        }

        Ok(functions)
    }

    /// TOML files in one record directory of a namespace, sorted by path. A
    /// missing directory returns no files.
    fn record_files(&self, namespace: &str, name: &str) -> Result<Vec<PathBuf>> {
        let dir = self.data_dir.join(namespace).join(name);
        if !dir.is_dir() {
            return Ok(Vec::new());
        }

        let entries = fs::read_dir(&dir).map_err(|source| Error::Io {
            path: dir.clone(),
            action: "read record directory",
            source,
        })?;

        let mut files = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|source| Error::Io {
                path: dir.clone(),
                action: "read record directory",
                source,
            })?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) == Some("toml") && path.is_file() {
                files.push(path);
            }
        }
        files.sort();

        Ok(files)
    }

    /// Read one property file. A `[orinium]` table is rejected, also when no
    /// schema is configured: the status is written as the `support` field.
    fn parse_property(
        &self,
        source: &str,
        path: &Path,
        validator: Option<&Validator>,
    ) -> Result<Property> {
        let mut document: toml::Value = self.parse(source, path)?;
        if document.get("orinium").is_some() {
            return Err(Error::Invalid {
                path: path.to_path_buf(),
                problems: vec![
                    "orinium: property files must not set this table; set the top-level \
                     support field instead"
                        .to_string(),
                ],
            });
        }
        self.check_schema(validator, &document, path)?;
        self.normalize(&mut document, path, Kind::Property)?;
        self.parse_value(document, path)
    }

    /// Read one type file. A `[orinium]` table is rejected, also when no
    /// schema is configured: the status is written as the `support` field.
    fn parse_type(
        &self,
        source: &str,
        path: &Path,
        validator: Option<&Validator>,
    ) -> Result<CssType> {
        let mut document: toml::Value = self.parse(source, path)?;
        if document.get("orinium").is_some() {
            return Err(Error::Invalid {
                path: path.to_path_buf(),
                problems: vec![
                    "orinium: type files must not set this table; set the top-level \
                     support field instead"
                        .to_string(),
                ],
            });
        }
        self.check_schema(validator, &document, path)?;
        self.normalize(&mut document, path, Kind::Type)?;
        self.parse_value(document, path)
    }

    /// Expand the short TOML forms into the canonical record fields.
    fn normalize(&self, document: &mut toml::Value, path: &Path, kind: Kind) -> Result<()> {
        normalize_record(document, kind).map_err(|problem| Error::Invalid {
            path: path.to_path_buf(),
            problems: vec![problem],
        })
    }

    fn check_schema(
        &self,
        validator: Option<&Validator>,
        document: &toml::Value,
        path: &Path,
    ) -> Result<()> {
        let Some(validator) = validator else {
            return Ok(());
        };

        let instance = serde_json::to_value(document).map_err(|error| Error::Json {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;

        let problems: Vec<String> = validator
            .iter_errors(&instance)
            .map(|error| {
                let field = field_path(&error.instance_path().to_string());
                format!("{field}: {error}")
            })
            .collect();

        if problems.is_empty() {
            Ok(())
        } else {
            Err(Error::Invalid {
                path: path.to_path_buf(),
                problems,
            })
        }
    }

    fn parse<T: DeserializeOwned>(&self, source: &str, path: &Path) -> Result<T> {
        toml::from_str(source).map_err(|error| Error::Toml {
            path: path.to_path_buf(),
            message: error.to_string(),
        })
    }

    fn parse_value<T: DeserializeOwned>(&self, value: toml::Value, path: &Path) -> Result<T> {
        value.try_into().map_err(|error| Error::Toml {
            path: path.to_path_buf(),
            message: error.to_string(),
        })
    }

    fn read(&self, path: &Path, action: &'static str) -> Result<String> {
        fs::read_to_string(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            action,
            source,
        })
    }
}

/// Expand the short TOML forms into the canonical record fields.
///
/// * `support` becomes the record's `orinium` table. For property/function it
///   is a bool flag (`implemented`). For type it is not set and support is
///   derived from values.
/// * `kind` defaults to `type` or `function`, and types get `<name>` as
///   `syntax` when it is omitted, and functions get `name()`.
/// * A value of a type without `type` belongs to that type.
fn normalize_record(document: &mut toml::Value, kind: Kind) -> std::result::Result<(), String> {
    let table = document
        .as_table_mut()
        .ok_or_else(|| "record must be a table".to_string())?;
    let Some(name) = table.get("name").and_then(toml::Value::as_str) else {
        return Ok(());
    };
    let name = name.to_string();
    if name.is_empty() {
        return Ok(());
    }

    let support = table.remove("support");
    let mut orinium = toml::Table::new();
    match kind {
        Kind::Property | Kind::Function => {
            let support = support.ok_or_else(|| "support: is required".to_string())?;
            let Some(flag) = support.as_bool() else {
                return Err("support: must be a boolean".to_string());
            };
            orinium.insert("implemented".into(), toml::Value::Boolean(flag));
        }
        Kind::Type => {
            if support.is_some() {
                return Err(
                    "support: type files must not set this field; support is derived from values"
                        .to_string(),
                );
            }
        }
    }

    match kind {
        Kind::Property => {}
        Kind::Type => {
            if !table.contains_key("kind") {
                table.insert("kind".into(), toml::Value::String("type".into()));
            }
            if !table.contains_key("syntax") {
                table.insert("syntax".into(), toml::Value::String(format!("<{name}>")));
            }
        }
        Kind::Function => {
            if !table.contains_key("kind") {
                table.insert("kind".into(), toml::Value::String("function".into()));
            }
            if !table.contains_key("syntax") {
                table.insert("syntax".into(), toml::Value::String(format!("{name}()")));
            }
        }
    }

    if kind == Kind::Type {
        if let Some(values) = table.get_mut("values").and_then(toml::Value::as_array_mut) {
            for value in values {
                fill_value_type(value, &name);
            }
        }
    }

    if kind == Kind::Property {
        if let Some(inline_types) = table.get_mut("inline_types") {
            let inline_types = inline_types
                .as_array_mut()
                .ok_or_else(|| "inline_types: must be an array".to_string())?;
            for item in inline_types {
                normalize_record(item, Kind::Type)?;
            }
        }
    }

    table.insert("orinium".into(), toml::Value::Table(orinium));

    Ok(())
}

/// A value of a type without `type` belongs to that type.
fn fill_value_type(value: &mut toml::Value, type_name: &str) {
    let Some(entry) = value.as_table_mut() else {
        return;
    };
    if !entry.contains_key("type") {
        entry.insert("type".into(), toml::Value::String(type_name.to_string()));
    }
}

/// Derive the record support from its values when values exist.
fn derive_support_from_values(
    values: &[owc_core::PropertyValue],
    fallback: SupportStatus,
) -> SupportStatus {
    SupportStatus::combine(&values.iter().map(|value| value.support).collect::<Vec<_>>())
        .unwrap_or(fallback)
}

fn bool_fallback(implemented: Option<bool>) -> SupportStatus {
    match implemented {
        Some(true) => SupportStatus::Supported,
        Some(false) => SupportStatus::NotYet,
        None => SupportStatus::Unknown,
    }
}

fn derive_property_support(property: &mut Property) {
    property.orinium.support = derive_support_from_values(
        &property.values,
        bool_fallback(property.orinium.implemented),
    );
    for css_type in &mut property.inline_types {
        css_type.orinium.support =
            derive_support_from_values(&css_type.values, SupportStatus::Unknown);
    }
}

fn derive_type_support(css_type: &mut CssType) {
    css_type.orinium.support = derive_support_from_values(&css_type.values, SupportStatus::Unknown);
}

fn derive_function_support(function: &mut Function) {
    function.orinium.support = derive_support_from_values(
        &function.values,
        bool_fallback(function.orinium.implemented),
    );
}

/// Add values that a property's associated types define but the property does
/// not list itself.
///
/// Associated types are the names in `types` and the inline types of the
/// property. Explicit property values take precedence by `syntax`. A value
/// that more than one type provides is added once, and its `type` becomes the
/// associated type that provided it.
fn infer_property_values(properties: &mut [Property], types: &[CssType]) {
    let by_name: HashMap<&str, &CssType> = types
        .iter()
        .map(|css_type| (css_type.name.as_str(), css_type))
        .collect();

    for property in properties {
        let mut seen: BTreeSet<String> = property
            .values
            .iter()
            .map(|value| value.syntax.clone())
            .collect();

        let mut associated: Vec<&str> = Vec::new();
        for name in property.types.iter().map(String::as_str).chain(
            property
                .inline_types
                .iter()
                .map(|css_type| css_type.name.as_str()),
        ) {
            if !associated.contains(&name) {
                associated.push(name);
            }
        }

        let mut inferred = Vec::new();
        for name in associated {
            let Some(css_type) = by_name.get(name) else {
                continue;
            };
            for value in &css_type.values {
                if !seen.insert(value.syntax.clone()) {
                    continue;
                }
                let mut inferred_value = value.clone();
                inferred_value.value_type = css_type.name.clone();
                inferred.push(inferred_value);
            }
        }
        property.values.extend(inferred);
    }
}

/// Turn a JSON Pointer such as `/specifications/0/url` into `specifications[0].url`.
fn field_path(pointer: &str) -> String {
    if pointer.is_empty() {
        return "document".to_string();
    }

    let mut field = String::new();
    for part in pointer.trim_start_matches('/').split('/') {
        if !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) {
            field.push('[');
            field.push_str(part);
            field.push(']');
        } else {
            if !field.is_empty() {
                field.push('.');
            }
            field.push_str(part);
        }
    }

    field
}

/// Rules shared by properties and types.
fn check_record(
    problems: &mut Vec<String>,
    path: &Path,
    name: &str,
    description: &str,
    specifications: &[Specification],
) {
    let file_stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    if file_stem != name {
        problems.push(format!(
            "name: \"{name}\" does not match the file name \"{file_stem}.toml\""
        ));
    }

    check_slug(problems, "name", name);
    check_text(problems, "description", description);
    check_specifications(problems, specifications);
}

/// Rules for types, without the file name check. Inline types use this.
fn check_type_fields(css_type: &CssType, problems: &mut Vec<String>) {
    if css_type.kind != Kind::Type {
        problems.push(format!("kind: must be \"{}\"", Kind::Type));
    }
    check_text(problems, "syntax", &css_type.syntax);
    if let Some(rev) = &css_type.rev {
        check_text(problems, "rev", rev);
    }
    check_values(&css_type.values, problems);
}

fn check_property(
    property: &Property,
    path: &Path,
    problems: &mut Vec<String>,
    type_names: &BTreeSet<&str>,
) {
    check_record(
        problems,
        path,
        &property.name,
        &property.description,
        &property.specifications,
    );
    if let Some(rev) = &property.rev {
        check_text(problems, "rev", rev);
    }

    if property.categories.is_empty() {
        problems.push("categories: at least one category is required".to_string());
    }
    let mut categories = BTreeSet::new();
    for (index, category) in property.categories.iter().enumerate() {
        check_slug(problems, &format!("categories[{index}]"), category);
        if !categories.insert(category) {
            problems.push(format!(
                "categories[{index}]: duplicate category \"{category}\""
            ));
        }
    }

    let is_shorthand = categories.iter().any(|category| *category == "shorthand");
    if is_shorthand && property.longhands.is_empty() {
        problems.push(
            "longhands: at least one longhand property is required for shorthand properties"
                .to_string(),
        );
    }
    if !is_shorthand && !property.longhands.is_empty() {
        problems.push("longhands: only allowed when categories contains \"shorthand\"".to_string());
    }
    let mut longhands = BTreeSet::new();
    for (index, longhand) in property.longhands.iter().enumerate() {
        let field = format!("longhands[{index}]");
        check_slug(problems, &field, longhand);
        if longhand == &property.name {
            problems.push(format!(
                "{field}: a shorthand property cannot list itself as a longhand"
            ));
        }
        if !longhands.insert(longhand) {
            problems.push(format!("{field}: duplicate longhand \"{longhand}\""));
        }
    }

    check_values(&property.values, problems);
    check_value_type_refs(&property.values, problems, type_names);
    check_references(problems, "types", "type", &property.types, type_names);

    for (index, css_type) in property.inline_types.iter().enumerate() {
        let mut inline_problems = Vec::new();
        check_slug(&mut inline_problems, "name", &css_type.name);
        check_text(&mut inline_problems, "description", &css_type.description);
        if !css_type.specifications.is_empty() {
            check_specifications(&mut inline_problems, &css_type.specifications);
        }
        check_type_fields(css_type, &mut inline_problems);
        check_type_value_refs(css_type, &mut inline_problems, type_names);
        for problem in inline_problems {
            problems.push(format!("inline_types[{index}].{problem}"));
        }
    }
}

fn check_type(css_type: &CssType, path: &Path, problems: &mut Vec<String>) {
    check_record(
        problems,
        path,
        &css_type.name,
        &css_type.description,
        &css_type.specifications,
    );
    check_type_fields(css_type, problems);
}

fn check_type_value_refs(
    css_type: &CssType,
    problems: &mut Vec<String>,
    type_names: &BTreeSet<&str>,
) {
    check_value_type_refs(&css_type.values, problems, type_names);
}

fn check_function(function: &Function, path: &Path, problems: &mut Vec<String>) {
    check_record(
        problems,
        path,
        &function.name,
        &function.description,
        &function.specifications,
    );
    if function.kind != Kind::Function {
        problems.push(format!("kind: must be \"{}\"", Kind::Function));
    }
    check_text(problems, "syntax", &function.syntax);
    if let Some(rev) = &function.rev {
        check_text(problems, "rev", rev);
    }
    check_values(&function.values, problems);
}

fn check_function_value_refs(
    function: &Function,
    problems: &mut Vec<String>,
    type_names: &BTreeSet<&str>,
) {
    for (index, value) in function.values.iter().enumerate() {
        let value_type = &value.value_type;
        if !type_names.contains(value_type.as_str()) {
            problems.push(format!(
                "values[{index}].type: unknown type \"{value_type}\" (no type file or inline type in this namespace)"
            ));
        }
    }
}

fn check_values(values: &[owc_core::PropertyValue], problems: &mut Vec<String>) {
    let mut seen = BTreeSet::new();
    for (index, value) in values.iter().enumerate() {
        let field = format!("values[{index}]");

        if value.syntax.trim().is_empty() {
            problems.push(format!("{field}.syntax: must not be empty"));
        }
        if !seen.insert(value.syntax.as_str()) {
            problems.push(format!(
                "{field}.syntax: duplicate value \"{}\"",
                value.syntax
            ));
        }

        if let Some(reason) = &value.reason {
            if reason.trim().is_empty() {
                problems.push(format!("{field}.reason: must not be empty"));
            }
            if value.support != SupportStatus::Partial {
                problems.push(format!(
                    "{field}.reason: only allowed when support is \"partial\""
                ));
            }
        }

        check_slug(problems, &format!("{field}.type"), &value.value_type);
    }
}

fn check_value_type_refs(
    values: &[owc_core::PropertyValue],
    problems: &mut Vec<String>,
    type_names: &BTreeSet<&str>,
) {
    for (index, value) in values.iter().enumerate() {
        let value_type = &value.value_type;
        if !type_names.contains(value_type.as_str()) {
            problems.push(format!(
                "values[{index}].type: unknown type \"{value_type}\" (no type file or inline type in this namespace)"
            ));
        }
    }
}

fn check_references(
    problems: &mut Vec<String>,
    field: &str,
    label: &str,
    values: &[String],
    known: &BTreeSet<&str>,
) {
    let mut seen = BTreeSet::new();
    for (index, value) in values.iter().enumerate() {
        let path = format!("{field}[{index}]");
        check_slug(problems, &path, value);
        if !known.contains(value.as_str()) {
            problems.push(format!(
                "{path}: unknown {label} \"{value}\" (no type file or inline type in this namespace)"
            ));
        }
        if !seen.insert(value) {
            problems.push(format!("{path}: duplicate {label} \"{value}\""));
        }
    }
}

fn check_specifications(problems: &mut Vec<String>, specifications: &[Specification]) {
    if specifications.is_empty() {
        problems.push("specifications: at least one specification is required".to_string());
    }
    for (index, specification) in specifications.iter().enumerate() {
        check_text(
            problems,
            &format!("specifications[{index}].name"),
            &specification.name,
        );
        if !is_http_url(&specification.url) {
            problems.push(format!(
                "specifications[{index}].url: \"{}\" must be an absolute http(s) URL",
                specification.url
            ));
        }
    }
}

fn check_text(problems: &mut Vec<String>, field: &str, value: &str) {
    if value.trim().is_empty() {
        problems.push(format!("{field}: must not be empty"));
    }
}

fn check_slug(problems: &mut Vec<String>, field: &str, value: &str) {
    if !is_slug(value) {
        problems.push(format!(
            "{field}: \"{value}\" must be a lowercase name such as \"display\""
        ));
    }
}

fn check_version(problems: &mut Vec<String>, field: &str, value: &str) {
    let parts: Vec<&str> = value.split('.').collect();
    let valid = parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    if !valid {
        problems.push(format!(
            "{field}: \"{value}\" must be a version such as \"0.1.0\""
        ));
    }
}

fn is_slug(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_lowercase() {
        return false;
    }

    let mut previous_hyphen = false;
    for &byte in &bytes[1..] {
        match byte {
            b'a'..=b'z' | b'0'..=b'9' => previous_hyphen = false,
            b'-' if !previous_hyphen => previous_hyphen = true,
            _ => return false,
        }
    }

    !previous_hyphen
}

fn is_http_url(value: &str) -> bool {
    let host = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"));

    matches!(host, Some(host) if !host.is_empty()) && !value.chars().any(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn write_metadata(root: &Path) {
        write(
            &root.join("metadata/dataset.toml"),
            r#"name = "Test"
version = "0.1.0"
schema_version = "0.1.0"
description = "Test dataset."
"#,
        );
    }

    fn write_type(root: &Path, name: &str, extra: &str) {
        write(
            &root.join(format!("css/types/{name}.toml")),
            &format!(
                r#"name = "{name}"
description = "Type {name}."

[[specifications]]
name = "Spec"
url = "https://example.com/spec"
{extra}
"#
            ),
        );
    }

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("owc-loader-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        write_metadata(&root);
        root
    }

    #[test]
    fn type_file_takes_precedence_over_inline_type() {
        let root = temp_root("inline");
        write_type(&root, "foo", "");
        write(
            &root.join("css/properties/a.toml"),
            r#"name = "a"
description = "A property."
categories = ["layout"]
support = true

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "foo"
support = "supported"
type = "foo"

[[values]]
syntax = "bar"
support = "supported"
type = "bar"

[[inline_types]]
name = "foo"
description = "Foo defined inline."

[[inline_types]]
name = "bar"
description = "Bar defined inline."
values = []
"#,
        );

        let dataset = Loader::new(&root).load().expect("dataset must load");
        let namespace = dataset.namespace("css").unwrap();
        let property = &namespace.properties[0];

        assert_eq!(
            property
                .inline_types
                .iter()
                .map(|css_type| css_type.name.as_str())
                .collect::<Vec<_>>(),
            vec!["bar"]
        );
        let foo = namespace
            .types
            .iter()
            .find(|css_type| css_type.name == "foo")
            .unwrap();
        assert_eq!(foo.syntax, "<foo>");
        let bar = namespace
            .types
            .iter()
            .find(|css_type| css_type.name == "bar")
            .unwrap();
        assert_eq!(bar.orinium.support, SupportStatus::Unknown);

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn infers_missing_property_values_from_associated_types() {
        let root = temp_root("inferred");
        write_type(
            &root,
            "foo",
            r#"
[[values]]
syntax = "foo"
support = "supported"

[[values]]
syntax = "shared"
support = "supported"

[[values]]
syntax = "from-foo"
support = "partial"
reason = "Partly supported."

[[values]]
syntax = "from-other-type"
support = "supported"
type = "bar"
"#,
        );
        write_type(
            &root,
            "bar",
            r#"
[[values]]
syntax = "bar"
support = "supported"

[[values]]
syntax = "shared"
support = "not-yet"

[[values]]
syntax = "from-bar"
support = "supported"
"#,
        );
        write_type(&root, "empty", "");
        write(
            &root.join("css/properties/a.toml"),
            r#"name = "a"
description = "A property with associated types."
categories = ["layout"]
types = ["foo", "bar", "empty"]
support = true

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "shared"
support = "not-yet"
type = "foo"

[[values]]
syntax = "only-explicit"
support = "supported"
type = "foo"
"#,
        );
        write(
            &root.join("css/properties/b.toml"),
            r#"name = "b"
description = "A property with an inline type."
categories = ["layout"]
support = true

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[inline_types]]
name = "inline"
description = "Inline type."

[[inline_types.values]]
syntax = "inline-value"
support = "supported"
"#,
        );

        let dataset = Loader::new(&root).load().expect("dataset must load");
        let namespace = dataset.namespace("css").unwrap();

        let a = namespace
            .properties
            .iter()
            .find(|property| property.name == "a")
            .unwrap();
        let values: Vec<(&str, SupportStatus, &str)> = a
            .values
            .iter()
            .map(|value| {
                (
                    value.syntax.as_str(),
                    value.support,
                    value.value_type.as_str(),
                )
            })
            .collect();
        assert_eq!(
            values,
            vec![
                ("shared", SupportStatus::NotYet, "foo"),
                ("only-explicit", SupportStatus::Supported, "foo"),
                ("foo", SupportStatus::Supported, "foo"),
                ("from-foo", SupportStatus::Partial, "foo"),
                ("from-other-type", SupportStatus::Supported, "foo"),
                ("bar", SupportStatus::Supported, "bar"),
                ("from-bar", SupportStatus::Supported, "bar"),
            ]
        );
        assert_eq!(
            a.values
                .iter()
                .filter(|value| value.syntax == "shared")
                .count(),
            1
        );

        let b = namespace
            .properties
            .iter()
            .find(|property| property.name == "b")
            .unwrap();
        assert_eq!(
            b.values
                .iter()
                .map(|value| value.syntax.as_str())
                .collect::<Vec<_>>(),
            vec!["inline-value"]
        );

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn loads_short_forms_for_support_and_type_values() {
        let root = temp_root("short");
        write(
            &root.join("css/properties/p.toml"),
            r#"name = "p"
description = "A property."
categories = ["layout"]
support = true

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[inline_types]]
name = "inline"
description = "Inline type."

[[inline_types.values]]
syntax = "auto"
support = "supported"

[[inline_types.values]]
syntax = "off"
support = "not-yet"
"#,
        );

        let dataset = Loader::new(&root).load().expect("dataset must load");
        let namespace = dataset.namespace("css").unwrap();
        let property = &namespace.properties[0];

        // Support is derived from values, not from top-level `support =`.
        assert_eq!(property.orinium.support, SupportStatus::Partial);
        assert_eq!(property.values.len(), 2);

        let inline = namespace
            .types
            .iter()
            .find(|css_type| css_type.name == "inline")
            .expect("inline type must exist");
        assert_eq!(inline.kind, Kind::Type);
        assert_eq!(inline.syntax, "<inline>");
        assert_eq!(inline.orinium.support, SupportStatus::Partial);
        assert!(
            inline
                .values
                .iter()
                .any(|value| value.syntax == "auto" && value.value_type == "inline")
        );

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn rejects_records_without_support() {
        let root = temp_root("missing-support");
        write_type(&root, "foo", "");
        write(
            &root.join("css/properties/p.toml"),
            r#"name = "p"
description = "A property."
categories = ["layout"]

[[specifications]]
name = "Spec"
url = "https://example.com/spec"
"#,
        );

        let error = Loader::new(&root).load().expect_err("support is required");
        assert!(
            error.to_string().contains("support: is required"),
            "{error}"
        );

        fs::remove_dir_all(&root).ok();
    }
}

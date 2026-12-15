//! Loads property and type definitions from TOML files.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use jsonschema::Validator;
use owc_core::{
    CssType, DatasetMetadata, FUNCTION_ITSELF_TYPE, Function, Kind, Namespace,
    PROPERTY_ITSELF_TYPE, Property, Specification, SupportStatus, TYPE_ITSELF_TYPE,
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
            let types = apply_type_status(types);

            infer_property_values(&mut properties, &types);

            let functions = self.load_functions(&name, schemas.fn_.as_ref(), &type_names)?;
            namespaces.push(Namespace::new(
                name,
                apply_property_status(properties),
                types,
                apply_function_status(functions),
            ));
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
        }

        Ok(properties)
    }

    /// Read one function file. A `[orinium]` table is rejected, also when no
    /// schema is configured: the status comes from the `function-itself` value.
    fn parse_function(
        &self,
        source: &str,
        path: &Path,
        validator: Option<&Validator>,
    ) -> Result<Function> {
        let document: toml::Value = self.parse(source, path)?;
        if document.get("orinium").is_some() {
            return Err(Error::Invalid {
                path: path.to_path_buf(),
                problems: vec![
                    "orinium: function files must not set this table; set the support of the \
                     function-itself value instead"
                        .to_string(),
                ],
            });
        }
        self.check_schema(validator, &document, path)?;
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
    /// schema is configured: the status comes from the `property-itself` value.
    fn parse_property(
        &self,
        source: &str,
        path: &Path,
        validator: Option<&Validator>,
    ) -> Result<Property> {
        let document: toml::Value = self.parse(source, path)?;
        if document.get("orinium").is_some() {
            return Err(Error::Invalid {
                path: path.to_path_buf(),
                problems: vec![
                    "orinium: property files must not set this table; set the support of the \
                     property-itself value instead"
                        .to_string(),
                ],
            });
        }
        self.check_schema(validator, &document, path)?;
        self.parse_value(document, path)
    }

    /// Read one type file. A `[orinium]` table is rejected, also when no
    /// schema is configured: the status comes from the `type-itself` value.
    fn parse_type(
        &self,
        source: &str,
        path: &Path,
        validator: Option<&Validator>,
    ) -> Result<CssType> {
        let document: toml::Value = self.parse(source, path)?;
        if document.get("orinium").is_some() {
            return Err(Error::Invalid {
                path: path.to_path_buf(),
                problems: vec![
                    "orinium: type files must not set this table; set the support of the \
                     type-itself value instead"
                        .to_string(),
                ],
            });
        }
        self.check_schema(validator, &document, path)?;
        self.parse_value(document, path)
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

/// Add values that a property's associated types define but the property does
/// not list itself.
///
/// Associated types are the names in `types` and the inline types of the
/// property. Explicit property values take precedence by `syntax`. A value
/// that more than one type provides is added once, and its `type` becomes the
/// associated type that provided it. Type marker values (`type-itself`) are
/// never inferred.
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
                if value.value_type == TYPE_ITSELF_TYPE {
                    continue;
                }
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

/// Set each property status from the value whose type is `property-itself`.
///
/// Values and type references do not add up to the property status, so one
/// partial value does not make the whole property partial.
fn apply_property_status(properties: Vec<Property>) -> Vec<Property> {
    properties
        .into_iter()
        .map(|mut property| {
            if let Some(value) = property
                .values
                .iter()
                .find(|value| value.value_type == PROPERTY_ITSELF_TYPE)
            {
                property.orinium.support = value.support;
            }
            property
        })
        .collect()
}

/// Set each type status from the value whose type is `type-itself`.
fn apply_type_status(types: Vec<CssType>) -> Vec<CssType> {
    types
        .into_iter()
        .map(|mut css_type| {
            if let Some(value) = css_type
                .values
                .iter()
                .find(|value| value.value_type == TYPE_ITSELF_TYPE)
            {
                css_type.orinium.support = value.support;
            }
            css_type
        })
        .collect()
}

/// Set each function status from the value whose type is `function-itself`.
fn apply_function_status(functions: Vec<Function>) -> Vec<Function> {
    functions
        .into_iter()
        .map(|mut function| {
            if let Some(value) = function
                .values
                .iter()
                .find(|value| value.value_type == FUNCTION_ITSELF_TYPE)
            {
                function.orinium.support = value.support;
            }
            function
        })
        .collect()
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
    check_values(
        &css_type.name,
        &css_type.values,
        TYPE_ITSELF_TYPE,
        "type name",
        problems,
    );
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

    check_values(
        &property.name,
        &property.values,
        PROPERTY_ITSELF_TYPE,
        "property name",
        problems,
    );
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
    check_values(
        &function.name,
        &function.values,
        FUNCTION_ITSELF_TYPE,
        "function name",
        problems,
    );
}

fn check_function_value_refs(
    function: &Function,
    problems: &mut Vec<String>,
    type_names: &BTreeSet<&str>,
) {
    for (index, value) in function.values.iter().enumerate() {
        let value_type = &value.value_type;
        if value_type == FUNCTION_ITSELF_TYPE {
            continue;
        }
        if !type_names.contains(value_type.as_str()) {
            problems.push(format!(
                "values[{index}].type: unknown type \"{value_type}\" (no type file or inline type in this namespace)"
            ));
        }
    }
}

fn check_values(
    record_name: &str,
    values: &[owc_core::PropertyValue],
    itself_type: &str,
    name_label: &str,
    problems: &mut Vec<String>,
) {
    if values.is_empty() {
        problems.push("values: at least one value is required".to_string());
    }

    let mut itself = 0;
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

        let value_type = &value.value_type;
        check_slug(problems, &format!("{field}.type"), value_type);
        if value_type == itself_type {
            itself += 1;
            if value.syntax != record_name {
                problems.push(format!(
                    "{field}.syntax: a {itself_type} value must match the {name_label} \"{record_name}\""
                ));
            }
        }
    }

    match itself {
        0 => problems.push(format!(
            "values: one value with type \"{itself_type}\" is required"
        )),
        1 => {}
        _ => problems.push(format!(
            "values: only one value may use type \"{itself_type}\""
        )),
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

    #[test]
    fn type_file_takes_precedence_over_inline_type() {
        let root = std::env::temp_dir().join(format!("owc-loader-inline-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();

        write(
            &root.join("metadata/dataset.toml"),
            r#"name = "Test"
version = "0.1.0"
schema_version = "0.1.0"
description = "Test dataset."
"#,
        );
        write(
            &root.join("css/types/type-itself.toml"),
            r#"name = "type-itself"
kind = "type"
description = "The type itself."
syntax = "<type>"

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "type-itself"
support = "unknown"
type = "type-itself"
"#,
        );
        write(
            &root.join("css/types/property-itself.toml"),
            r#"name = "property-itself"
kind = "type"
description = "The property itself."
syntax = "<property>"

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "property-itself"
support = "unknown"
type = "type-itself"
"#,
        );
        write(
            &root.join("css/types/foo.toml"),
            r#"name = "foo"
kind = "type"
description = "Foo from a type file."
syntax = "<foo-file>"

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "foo"
support = "supported"
type = "type-itself"
"#,
        );
        write(
            &root.join("css/properties/a.toml"),
            r#"name = "a"
description = "A property."
categories = ["layout"]

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "a"
support = "supported"
type = "property-itself"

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
kind = "type"
description = "Foo defined inline."
syntax = "<foo-inline>"

[[inline_types.values]]
syntax = "foo"
support = "supported"
type = "type-itself"

[[inline_types]]
name = "bar"
kind = "type"
description = "Bar defined inline."
syntax = "<bar>"

[[inline_types.values]]
syntax = "bar"
support = "partial"
type = "type-itself"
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
        assert_eq!(foo.syntax, "<foo-file>");
        let bar = namespace
            .types
            .iter()
            .find(|css_type| css_type.name == "bar")
            .unwrap();
        assert_eq!(bar.orinium.support, SupportStatus::Partial);

        fs::remove_dir_all(&root).ok();
    }
    #[test]
    fn infers_missing_property_values_from_associated_types() {
        let root = std::env::temp_dir().join(format!("owc-loader-inferred-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();

        write(
            &root.join("metadata/dataset.toml"),
            r#"name = "Test"
version = "0.1.0"
schema_version = "0.1.0"
description = "Test dataset."
"#,
        );
        for marker in [
            r#"name = "type-itself"
kind = "type"
description = "The type itself."
syntax = "<type>"

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "type-itself"
support = "unknown"
type = "type-itself"
"#,
            r#"name = "property-itself"
kind = "type"
description = "The property itself."
syntax = "<property>"

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "property-itself"
support = "unknown"
type = "type-itself"
"#,
        ] {
            let name = if marker.contains("property-itself") {
                "property-itself"
            } else {
                "type-itself"
            };
            write(&root.join(format!("css/types/{name}.toml")), marker);
        }
        write(
            &root.join("css/types/foo.toml"),
            r#"name = "foo"
kind = "type"
description = "Foo type."
syntax = "<foo>"

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "foo"
support = "supported"
type = "type-itself"

[[values]]
syntax = "shared"
support = "supported"
type = "foo"

[[values]]
syntax = "from-foo"
support = "partial"
reason = "Partly supported."
type = "foo"

[[values]]
syntax = "from-other-type"
support = "supported"
type = "bar"
"#,
        );
        write(
            &root.join("css/types/bar.toml"),
            r#"name = "bar"
kind = "type"
description = "Bar type."
syntax = "<bar>"

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "bar"
support = "supported"
type = "type-itself"

[[values]]
syntax = "shared"
support = "not-yet"
type = "bar"

[[values]]
syntax = "from-bar"
support = "supported"
type = "bar"
"#,
        );
        write(
            &root.join("css/types/empty.toml"),
            r#"name = "empty"
kind = "type"
description = "A type with no value of its own."
syntax = "<empty>"

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "empty"
support = "supported"
type = "type-itself"
"#,
        );
        write(
            &root.join("css/properties/a.toml"),
            r#"name = "a"
description = "A property with associated types."
categories = ["layout"]
types = ["foo", "bar", "empty"]

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "a"
support = "supported"
type = "property-itself"

[[values]]
syntax = "shared"
support = "unsupported"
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
types = []

[[specifications]]
name = "Spec"
url = "https://example.com/spec"

[[values]]
syntax = "b"
support = "supported"
type = "property-itself"

[[inline_types]]
name = "inline"
kind = "type"
description = "Inline type."
syntax = "<inline>"

[[inline_types.values]]
syntax = "inline"
support = "supported"
type = "type-itself"

[[inline_types.values]]
syntax = "inline-value"
support = "supported"
type = "inline"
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
                ("a", SupportStatus::Supported, "property-itself"),
                ("shared", SupportStatus::Unsupported, "foo"),
                ("only-explicit", SupportStatus::Supported, "foo"),
                ("from-foo", SupportStatus::Partial, "foo"),
                ("from-other-type", SupportStatus::Supported, "foo"),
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
            vec!["b", "inline-value"]
        );

        fs::remove_dir_all(&root).ok();
    }
}

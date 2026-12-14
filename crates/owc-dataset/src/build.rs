//! Deterministic JSON generation for the website.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use owc_core::{MANIFEST_FILE_NAME, Manifest};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::loader::Dataset;

/// Name of the generated manifest file.
pub const MANIFEST_FILE: &str = MANIFEST_FILE_NAME;

/// Generated files, keyed by file name.
#[derive(Debug, Clone)]
pub struct Output {
    files: BTreeMap<String, String>,
}

impl Output {
    /// All generated files.
    pub fn files(&self) -> &BTreeMap<String, String> {
        &self.files
    }

    /// One generated file by name.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.files.get(name).map(String::as_str)
    }

    /// Write every generated file into `dir`.
    pub fn write(&self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir).map_err(|source| Error::Io {
            path: dir.to_path_buf(),
            action: "create output directory",
            source,
        })?;

        for (name, contents) in &self.files {
            let path = dir.join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|source| Error::Io {
                    path: parent.to_path_buf(),
                    action: "create output directory",
                    source,
                })?;
            }
            fs::write(&path, contents).map_err(|source| Error::Io {
                path,
                action: "write output file",
                source,
            })?;
        }

        Ok(())
    }
}

/// Build the generated JSON documents for a dataset.
///
/// Records are sorted by name and JSON keys keep the struct field order, so
/// the same input always produces the same output.
pub fn render(dataset: &Dataset) -> Result<Output> {
    let mut files = BTreeMap::new();
    let mut namespaces = BTreeMap::new();

    for namespace in &dataset.namespaces {
        let mut properties = namespace.properties.clone();
        properties.sort_by(|left, right| left.name.cmp(&right.name));

        let mut types = namespace.types.clone();
        types.sort_by(|left, right| left.name.cmp(&right.name));

        let mut functions = namespace.functions.clone();
        functions.sort_by(|left, right| left.name.cmp(&right.name));

        let properties_file = namespace.properties_file();
        let types_file = namespace.types_file();
        let functions_file = namespace.functions_file();
        files.insert(
            properties_file.clone(),
            json(&properties, &properties_file)?,
        );
        files.insert(types_file.clone(), json(&types, &types_file)?);
        files.insert(functions_file.clone(), json(&functions, &functions_file)?);
        namespaces.insert(namespace.name.clone(), namespace.counts());
    }

    let manifest = Manifest::new(&dataset.metadata, namespaces);
    files.insert(MANIFEST_FILE.to_string(), json(&manifest, MANIFEST_FILE)?);

    Ok(Output { files })
}

fn json<T: Serialize>(value: &T, file: &str) -> Result<String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|error| Error::Json {
        path: PathBuf::from(file),
        message: error.to_string(),
    })?;
    text.push('\n');
    Ok(text)
}

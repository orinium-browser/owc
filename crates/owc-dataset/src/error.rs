//! Errors returned by the dataset loader and generator.
//!
//! Every error names the file and, where possible, the field that caused it.

use std::path::{Path, PathBuf};

/// Result type used by this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// A dataset error.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file could not be read or written.
    #[error("{}: cannot {}: {}", .path.display(), .action, .source)]
    Io {
        /// File or directory involved.
        path: PathBuf,
        /// Action that failed, for example `read file`.
        action: &'static str,
        /// Underlying error.
        #[source]
        source: std::io::Error,
    },

    /// A file is not valid TOML, or a required field has the wrong type.
    #[error("{}: invalid TOML: {}", .path.display(), .message)]
    Toml {
        /// File involved.
        path: PathBuf,
        /// Parser message with line and column.
        message: String,
    },

    /// A file breaks one or more dataset rules.
    #[error("{}", describe(.path, .problems))]
    Invalid {
        /// File or directory involved.
        path: PathBuf,
        /// One entry per problem, each starting with the field name.
        problems: Vec<String>,
    },

    /// Two files define the same record.
    #[error(
        "{}: duplicate {} name \"{}\" (already defined in {})",
        .path.display(),
        .kind,
        .name,
        .other.display()
    )]
    Duplicate {
        /// Record kind, for example `property`.
        kind: &'static str,
        /// File with the duplicate.
        path: PathBuf,
        /// File that defined the name first.
        other: PathBuf,
        /// Duplicated name.
        name: String,
    },

    /// The JSON Schema could not be loaded or compiled.
    #[error("{}: schema error: {}", .path.display(), .message)]
    Schema {
        /// Schema file involved.
        path: PathBuf,
        /// Compiler message.
        message: String,
    },

    /// A generated document could not be serialized.
    #[error("{}: cannot generate JSON: {}", .path.display(), .message)]
    Json {
        /// Output file involved.
        path: PathBuf,
        /// Serializer message.
        message: String,
    },
}

fn describe(path: &Path, problems: &[String]) -> String {
    let mut message = format!("{}: {} problem(s) found", path.display(), problems.len());
    for problem in problems {
        message.push_str("\n  - ");
        message.push_str(problem);
    }
    message
}

//! Static website generator for the OWC dataset.
//!
//! The crate reads the JSON that `owc build` writes and renders plain HTML.
//! It needs no JavaScript framework and no server.

use std::path::PathBuf;

mod html;
mod render;

pub use html::normalize_base;
pub use render::{SiteData, write_pages};

/// Result type used by this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// A site generation error.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file or directory could not be read or written.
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

    /// A generated JSON file could not be read.
    #[error("{}: cannot read JSON: {}", .path.display(), .message)]
    Json {
        /// File involved.
        path: PathBuf,
        /// Parser message.
        message: String,
    },

    /// Generated JSON could not be encoded.
    #[error("cannot encode JSON: {message}")]
    Serialize {
        /// Encoder message.
        message: String,
    },
}

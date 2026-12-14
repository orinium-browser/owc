//! Loads, validates and generates the OWC dataset.

mod build;
mod error;
mod loader;

pub use build::{MANIFEST_FILE, Output, render};
pub use error::{Error, Result};
pub use loader::{Dataset, Loader};

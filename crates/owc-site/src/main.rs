//! `owc-site` command line interface.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use owc_core::MANIFEST_FILE_NAME;
use owc_site::{Error, SiteData, normalize_base, write_pages};

/// Build the static OWC website from the generated JSON.
///
/// The namespaces to copy come from `manifest.json`.
#[derive(Debug, Parser)]
#[command(name = "owc-site", version, about)]
struct Cli {
    /// Directory that holds the generated JSON files.
    #[arg(long, default_value = "dist", value_name = "DIR")]
    data: PathBuf,

    /// Directory with static assets (CSS, JavaScript).
    #[arg(long, default_value = "site/public", value_name = "DIR")]
    public: PathBuf,

    /// Output directory for the website.
    #[arg(long, default_value = "site/dist", value_name = "DIR")]
    out: PathBuf,

    /// Base path for links. Use /owc for a GitHub Pages project site, where
    /// the site is served from https://<owner>.github.io/owc/.
    #[arg(long, env = "OWC_BASE", default_value = "/", value_name = "PATH")]
    base: String,
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    match run(&cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> owc_site::Result<()> {
    let data = SiteData::load(&cli.data)?;
    let base = normalize_base(&cli.base);

    // Start from an empty directory so no page from an earlier build survives.
    if cli.out.exists() {
        fs::remove_dir_all(&cli.out).map_err(|source| Error::Io {
            path: cli.out.clone(),
            action: "clear output directory",
            source,
        })?;
    }
    create_dir(&cli.out)?;

    copy_dir(&cli.public, &cli.out)?;

    let json_dir = cli.out.join("data");
    create_dir(&json_dir)?;

    let manifest = cli.data.join(MANIFEST_FILE_NAME);
    fs::copy(&manifest, json_dir.join(MANIFEST_FILE_NAME)).map_err(|source| Error::Io {
        path: manifest,
        action: "copy generated JSON",
        source,
    })?;

    // Every namespace is copied to `data/<namespace>/`, so a new namespace
    // needs no change here.
    for namespace in &data.namespaces {
        for name in [
            namespace.properties_file(),
            namespace.types_file(),
            namespace.functions_file(),
        ] {
            let from = cli.data.join(&name);
            let to = json_dir.join(&name);
            if let Some(parent) = to.parent() {
                create_dir(parent)?;
            }
            fs::copy(&from, &to).map_err(|source| Error::Io {
                path: from,
                action: "copy generated JSON",
                source,
            })?;
        }
    }

    write_pages(&data, &base, &cli.out)?;

    println!(
        "ok: wrote {} namespaces to {} (base {})",
        data.namespaces.len(),
        cli.out.display(),
        if base.is_empty() { "/" } else { &base },
    );

    Ok(())
}

fn create_dir(dir: &Path) -> owc_site::Result<()> {
    fs::create_dir_all(dir).map_err(|source| Error::Io {
        path: dir.to_path_buf(),
        action: "create directory",
        source,
    })
}

fn copy_dir(from: &Path, to: &Path) -> owc_site::Result<()> {
    let entries = fs::read_dir(from).map_err(|source| Error::Io {
        path: from.to_path_buf(),
        action: "read asset directory",
        source,
    })?;

    for entry in entries {
        let entry = entry.map_err(|source| Error::Io {
            path: from.to_path_buf(),
            action: "read asset directory",
            source,
        })?;
        let path = entry.path();
        let target = to.join(entry.file_name());

        if path.is_dir() {
            create_dir(&target)?;
            copy_dir(&path, &target)?;
        } else {
            fs::copy(&path, &target).map_err(|source| Error::Io {
                path,
                action: "copy asset",
                source,
            })?;
        }
    }

    Ok(())
}

//! `owc` command line interface.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use owc_dataset::{Loader, render};

/// Orinium Web Compatibility dataset tool.
#[derive(Debug, Parser)]
#[command(name = "owc", version, about)]
struct Cli {
    /// Directory that holds `metadata/` and the `css/` namespace.
    #[arg(long, global = true, default_value = "data", value_name = "DIR")]
    data: PathBuf,

    /// JSON Schema used to validate property files.
    #[arg(
        long,
        global = true,
        default_value = "schema/css/property.schema.json",
        value_name = "FILE"
    )]
    schema: PathBuf,

    /// Output directory for generated JSON.
    #[arg(long, global = true, default_value = "dist", value_name = "DIR")]
    out: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Validate the dataset without writing output.
    Validate,
    /// Validate the dataset and write JSON for the website.
    Build,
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

fn run(cli: &Cli) -> owc_dataset::Result<()> {
    let dataset = Loader::new(&cli.data).with_schema(&cli.schema).load()?;
    let counts = format!(
        "{} {} and {} {}",
        dataset.property_count(),
        plural("property", "properties", dataset.property_count()),
        dataset.type_count(),
        plural("type", "types", dataset.type_count()),
    );

    match cli.command {
        Command::Validate => {
            println!(
                "ok: {counts} validated (dataset {}, schema {})",
                dataset.metadata.version, dataset.metadata.schema_version,
            );
            Ok(())
        }
        Command::Build => {
            let output = render(&dataset)?;
            output.write(&cli.out)?;
            let files: Vec<String> = dataset
                .namespaces
                .iter()
                .flat_map(|namespace| [namespace.properties_file(), namespace.types_file()])
                .collect();
            println!(
                "ok: wrote {counts} to {} ({}, {})",
                cli.out.display(),
                files.join(", "),
                owc_dataset::MANIFEST_FILE,
            );
            Ok(())
        }
    }
}

fn plural(singular: &'static str, plural: &'static str, count: usize) -> &'static str {
    if count == 1 { singular } else { plural }
}

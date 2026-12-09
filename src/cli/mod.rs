use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "rust-pptx",
    version,
    about = "CLI and MCP server for SVG-to-PPTX"
)]
pub struct Cli {
    /// Override SQLite database path (default: ~/.rust-pptx/store.db)
    #[arg(long, env = "RUST_PPTX_DB", global = true)]
    pub db: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Start the local Streamable HTTP MCP server on 127.0.0.1
    Serve {
        /// Port to listen on
        #[arg(long, default_value_t = 3000)]
        port: u16,
    },
    /// Build a PPTX file from local SVGs or a stored project
    Build,
    /// Validate an SVG file against the ppt-master contract
    Check,
    /// Render an SVG file to PNG using resvg
    Preview,
    /// Inspect stored projects, slides, and export history
    Project,
}

pub async fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Serve { port } => {
            tracing::info!(port, "serve subcommand is not implemented yet (TSK-002)");
            bail!("`serve` is not implemented yet")
        }
        Command::Build => bail!("`build` is not implemented yet"),
        Command::Check => bail!("`check` is not implemented yet"),
        Command::Preview => bail!("`preview` is not implemented yet"),
        Command::Project => bail!("`project` is not implemented yet"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_serve_default_port() {
        let cli = Cli::try_parse_from(["rust-pptx", "serve"]).expect("parse serve");
        match cli.command {
            Command::Serve { port } => assert_eq!(port, 3000),
            other => panic!("unexpected command: {other:?}"),
        }
    }
}

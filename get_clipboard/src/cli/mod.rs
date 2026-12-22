pub mod args;
pub mod handlers;
mod stats_view;

use anyhow::Result;
use clap::Parser;

pub fn run() -> Result<()> {
    let cli = args::Cli::parse();
    handlers::dispatch(cli)
}

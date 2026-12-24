//! Command line front end of balance-mcp.

mod cli;
mod files;
mod server;
mod show;

use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    match cli::execute(&cli::Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::from(cli::INVALID_INPUT)
        }
    }
}

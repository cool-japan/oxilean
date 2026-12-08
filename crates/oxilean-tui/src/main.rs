//! The `oxilean-tui` binary: parses the command line and runs the TUI (see the library).

#![forbid(unsafe_code)]

use clap::Parser;

fn main() {
    let cli = oxilean_tui::app::cli::Cli::parse();
    if let Err(e) = oxilean_tui::app::run(cli) {
        eprintln!("oxilean-tui: {e}");
        std::process::exit(1);
    }
}

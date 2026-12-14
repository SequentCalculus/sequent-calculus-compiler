//! This module contains the command for flattening nested core matches.

use std::path::PathBuf;

use super::print_stdout;
use driver::{Driver, PrintMode};

#[derive(clap::Args)]
pub struct Args {
    filepath: PathBuf,
}

pub fn exec(cmd: Args, colored: bool) -> miette::Result<()> {
    let mut drv = Driver::new();
    let flattened = drv.flatten(&cmd.filepath);
    let flattened = match flattened {
        Ok(flattened) => flattened,
        Err(err) => return Err(drv.error_to_report(err, &cmd.filepath)),
    };
    drv.print_flattened(&cmd.filepath, PrintMode::Textual)?;
    print_stdout(&flattened, colored);
    Ok(())
}

//! This module defines the command-line interface of the `scc` compiler.

use clap::{Parser, Subcommand};
use printer::{ColorChoice, Print, PrintCfg, StandardStream};

mod check;
mod clean;
mod codegen;
mod compile;
mod fmt;
mod focus;
mod gen_completions;
mod linearize;
mod monomorphize;
mod optimize;
mod shrink;
mod split;
mod texify;
#[cfg(debug_assertions)]
mod uniquify;

/// This function prints a given `printable` object to stdout. The `colored` flag controls whether
/// the result of printing is colorful.
pub fn print_stdout<P: Print>(printable: &P, colored: bool) {
    let mut stream = Box::new(StandardStream::stdout(ColorChoice::Auto));
    if colored {
        printable
            .print_colored(&PrintCfg::default(), &mut stream)
            .expect("Failed to print to stdout");
    } else {
        printable
            .print_io(&PrintCfg::default(), &mut stream)
            .expect("Failed to print to stdout");
    }
}

/// This function executes the compiler. It parses the command to perform and then performs it.
pub fn exec() -> miette::Result<()> {
    use Command::*;
    let cli = Cli::parse();
    match cli.command {
        Check(args) => check::exec(args),
        Clean(args) => clean::exec(args),
        Codegen(args) => codegen::exec(args),
        Compile(args) => compile::exec(args, !cli.no_color),
        #[cfg(debug_assertions)]
        Uniquify(args) => uniquify::exec(args, !cli.no_color),
        Focus(args) => focus::exec(args, !cli.no_color),
        Fmt(args) => fmt::exec(args, !cli.no_color),
        Linearize(args) => linearize::exec(args, !cli.no_color),
        Optimize(args) => optimize::exec(args, !cli.no_color),
        Shrink(args) => shrink::exec(args, !cli.no_color),
        Split(args) => split::exec(args, !cli.no_color),
        Texify(args) => texify::exec(args),
        GenerateCompletion(args) => gen_completions::exec(args),
        Monomorphize(args) => monomorphize::exec(args, !cli.no_color),
    }
}

/// This is the scc compiler.
#[derive(Parser)]
#[clap(version, author, about, long_about = None)]
struct Cli {
    #[clap(subcommand)]
    command: Command,
    #[clap(short, long)]
    no_color: bool,
}

/// This enum encodes the commands the compiler can execute.
#[derive(Subcommand)]
enum Command {
    /// Format a Fun source code file
    Fmt(fmt::Args),
    /// Typecheck a file
    Check(check::Args),
    /// Delete all intermediate files
    Clean(clean::Args),
    /// Generate assembly code or mcode for a file
    Codegen(codegen::Args),
    /// Compile a file to Core
    Compile(compile::Args),
    /// Uniquify a file compiled to Core
    #[cfg(debug_assertions)]
    Uniquify(uniquify::Args),
    /// Focus the definitions of a file
    Focus(focus::Args),
    /// Linearize the definitions of a file
    Linearize(linearize::Args),
    /// Shrink the definitions of a file to AxCut
    Shrink(shrink::Args),
    /// Optimize an AxCut program
    Optimize(optimize::Args),
    /// Type-split the declarations of a file
    Split(split::Args),
    /// Print program representations as LaTeX code
    Texify(texify::Args),
    /// Generate completion scripts for various shells
    GenerateCompletion(gen_completions::Args),
    /// Monomorphize a file
    Monomorphize(monomorphize::Args),
}

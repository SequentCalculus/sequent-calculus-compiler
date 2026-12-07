//! This module defines the names of mcode. There are four categories of names: variables, labels,
//! functions, and constants. Each category has its own type, so that names of different
//! categories cannot be confused. A valid name has the form `[A-Za-z_][A-Za-z0-9_]*` and is not a
//! keyword.

use printer::{Alloc, Builder, DocAllocator, Print, PrintCfg};

/// This struct defines the name of a variable. Variables hold values at run time. They are bound
/// by operations, `fetch`, `new`, `get`, `check`, `let`, the parameters of the first label,
/// function parameters, and the parameters of `extern` clauses.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Variable(pub String);

/// This struct defines the name of a label. Labels are declared by `def` and are the targets of
/// `jump`, `switch`, functions, and `extern` clauses.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Label(pub String);

/// This struct defines the name of a function. Functions are declared by `fun`. Their names are
/// values, so they can be stored and called indirectly with `invoke`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FunctionName(pub String);

/// This struct defines the name of a constant block. Constant blocks are declared by `val`. Their
/// names are values, so they can be stored and read with `fetch`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConstantName(pub String);

impl Print for Variable {
    /// This implementation prints the name of the variable.
    fn print<'a>(&'a self, _cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        alloc.text(self.0.as_str())
    }
}

impl Print for Label {
    /// This implementation prints the name of the label.
    fn print<'a>(&'a self, _cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        alloc.text(self.0.as_str())
    }
}

impl Print for FunctionName {
    /// This implementation prints the name of the function.
    fn print<'a>(&'a self, _cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        alloc.text(self.0.as_str())
    }
}

impl Print for ConstantName {
    /// This implementation prints the name of the constant block.
    fn print<'a>(&'a self, _cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        alloc.text(self.0.as_str())
    }
}

/// The keywords of mcode. They cannot be used as names.
pub const KEYWORDS: [&str; 28] = [
    "def",
    "fun",
    "val",
    "let",
    "jump",
    "switch",
    "invoke",
    "extern",
    "undefined",
    "fetch",
    "new",
    "get",
    "set",
    "delete",
    "check",
    "null",
    "add",
    "sub",
    "mul",
    "div",
    "mod",
    "and",
    "xor",
    "equ",
    "sma",
    "gre",
    // `slt` and `sgt` are internal extensions of the Rust parser of mcode
    "slt",
    "sgt",
];

/// This function checks whether a string is a valid name in mcode, i.e., whether it has the form
/// `[A-Za-z_][A-Za-z0-9_]*` and is not a keyword.
/// - `name` is the string to check.
pub fn is_valid_name(name: &str) -> bool {
    let mut characters = name.chars();
    let valid_start = characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_');
    valid_start
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
        && !KEYWORDS.contains(&name)
}

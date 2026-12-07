//! This crate contains mcode, the target language of the translation from AxCut. mcode is an
//! abstract machine language with named variables, labels annotated with their free variables,
//! functions with positional parameters, constant blocks, and opaque heap blocks. Its syntax is
//! defined in the README of the machine-code repository
//! (<https://github.com/se-tuebingen/machine-code>), which this crate follows exactly. The
//! [syntax] module defines the abstract syntax tree.

pub mod syntax;

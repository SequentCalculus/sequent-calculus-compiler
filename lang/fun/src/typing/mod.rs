//! This module defines typechecking in Fun. Signatures of top-level functions are annotated, all
//! other types are inferred, including the overload of each call (see [`inference`]).

pub mod errors;
pub mod inference;
pub mod symbol_table;

pub use errors::Error;
pub use symbol_table::{SymbolTable, build_symbol_table};

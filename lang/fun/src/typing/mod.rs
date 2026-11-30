//! This module defines typechecking in Fun. Signatures of top-level functions are annotated, all
//! other types are inferred (see [`inference`]), including the type arguments of calls,
//! constructors and destructors and the overload of each call. Type parameters are rigid where
//! they are bound, i.e., in the body of a generic definition and in a clause binding the own type
//! parameters of an xtor, and must not be used outside of their scope.

pub mod errors;
pub mod inference;
pub mod symbol_table;

pub use errors::Error;
pub use symbol_table::{SymbolTable, build_symbol_table};

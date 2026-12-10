//! This crate contains the translation from linearized [AxCut](axcut) into [mcode](mcode), the
//! abstract machine language of the machine-code repository. The translation follows the formal
//! translation in that repository. Each AxCut variable is held by the mcode variable with its name
//! and id, and the translation keeps track of the [context](context::Context) of each statement.
//! Each top-level definition becomes a label, and the remaining parts of the bodies which need
//! their own label in mcode are emitted as further labels. Each clause of a closure becomes a
//! function, and the functions of a closure are collected in a constant block, its method table.

pub mod context;
pub mod layout;
pub mod names;
pub mod program;
pub mod statements;
pub mod translating;

pub use program::translate_program;

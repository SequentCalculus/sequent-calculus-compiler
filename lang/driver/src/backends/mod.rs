//! This module contains the compiler logic for generating assembly files and subsequent
//! compilation to object files and linking for the different backends, as well as for generating
//! mcode files.

pub mod aarch64;
pub mod mcode;
pub mod rv64;
pub mod x86_64;

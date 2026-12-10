//! This module contains the errors of the driver.

use thiserror::Error;

use miette::Diagnostic;

#[derive(Error, Diagnostic, Debug, Clone)]
pub enum DriverError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    ParseError(#[from] fun::parser::result::ParseError),
    #[error(transparent)]
    #[diagnostic(transparent)]
    TypeError(#[from] fun::typing::errors::Error),
    #[error("Unable to find binary {bin_name}")]
    #[diagnostic(code("D-001"))]
    BinaryNotFound { bin_name: String },
    #[error("Core pattern compilation failed: {0:?}")]
    #[diagnostic(code("D-002"))]
    PatternCompilationError(core_lang::pattern_typing::PatternError),
    #[error("Flat Core type checking failed: {0:?}")]
    #[diagnostic(code("D-003"))]
    CoreTypingError(core_lang::typing::TypingError),
}

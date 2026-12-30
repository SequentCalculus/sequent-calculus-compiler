use miette::{Diagnostic, SourceSpan};
use thiserror::Error;

/// Non-fatal diagnostics collected during typechecking.
#[derive(Debug, Clone, PartialEq, Eq, Error, Diagnostic)]
pub enum Warning {
    #[error("This clause is unreachable because preceding clauses already cover it.")]
    #[diagnostic(code("W-001"), severity(Warning))]
    RedundantClause {
        #[label]
        span: SourceSpan,
    },
}

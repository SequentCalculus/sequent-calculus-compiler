//! This module contains the translation of the [`PrintI64`] statement.

use axcut::syntax::statements::PrintI64;
use mcode::syntax::{ExternClause, Statement};

use crate::renaming::Renaming;
use crate::translating::{Translating, TranslatingState};

impl Translating for PrintI64 {
    type Target = Statement;

    /// This implementation outputs the value of the variable via `extern output(x, () -> l)`. The
    /// remaining statement becomes the body of the fresh label `l`, which sees all variables
    /// because `extern` keeps them. The newline flag is ignored for now, so `print_i64` and
    /// `println_i64` are translated the same way.
    fn translate(&self, rho: Renaming, state: &mut TranslatingState) -> Self::Target {
        let argument = rho.lookup(&self.var).clone().into();
        let target = state.emit_def("print", |state| self.next.translate(rho, state));
        Statement::Extern {
            name: "output".to_string(),
            arguments: vec![argument],
            clauses: vec![ExternClause {
                parameters: vec![],
                target,
            }],
        }
    }
}

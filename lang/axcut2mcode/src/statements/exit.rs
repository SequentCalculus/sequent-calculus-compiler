//! This module contains the translation of the [`Exit`] statement.

use axcut::syntax::statements::Exit;
use mcode::syntax::Statement;

use crate::renaming::Renaming;
use crate::translating::{Translating, TranslatingState};

impl Translating for Exit {
    type Target = Statement;

    /// This implementation exits with the value of the variable via `extern exit(x)`.
    fn translate(&self, rho: Renaming, _state: &mut TranslatingState) -> Self::Target {
        Statement::Extern {
            name: "exit".to_string(),
            arguments: vec![rho.lookup(&self.var).clone().into()],
            clauses: vec![],
        }
    }
}

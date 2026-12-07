//! This module contains the translation of the [`Literal`] statement.

use axcut::syntax::statements::Literal;
use mcode::syntax::{Statement, Value};

use crate::renaming::Renaming;
use crate::translating::{Translating, TranslatingState};

impl Translating for Literal {
    type Target = Statement;

    /// This implementation binds a fresh variable to the literal with `let x = n`. Negative
    /// literals are written as words in two's complement.
    fn translate(&self, mut rho: Renaming, state: &mut TranslatingState) -> Self::Target {
        let target = state.names.fresh_variable(&self.var.name);
        rho.push(self.var.clone(), target.clone());
        Statement::Let {
            // the cast reinterprets the bits, which is two's complement for negative literals
            bindings: vec![(target, Value::Word(self.lit as u64).into())],
            next: Box::new(self.next.translate(rho, state)),
        }
    }
}

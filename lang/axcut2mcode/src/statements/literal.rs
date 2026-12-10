//! This module contains the translation of the [`Literal`] statement.

use axcut::syntax::statements::Literal;
use mcode::syntax::{Statement, Value};

use crate::context::Context;
use crate::names::variable;
use crate::translating::{Translating, TranslatingState};

impl Translating for Literal {
    type Target = Statement;

    /// This implementation binds the variable to the literal with `let x = n`. Negative literals
    /// are written as words in two's complement.
    fn translate(&self, mut context: Context, state: &mut TranslatingState) -> Self::Target {
        let target = variable(&self.var);
        context.push(self.var.clone());
        Statement::Let {
            // the cast reinterprets the bits, which is two's complement for negative literals
            bindings: vec![(target, Value::Word(self.lit as u64).into())],
            next: Box::new(self.next.translate(context, state)),
        }
    }
}

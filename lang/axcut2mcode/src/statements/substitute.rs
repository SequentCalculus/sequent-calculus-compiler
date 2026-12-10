//! This module contains the translation of the [`Substitute`] statement.

use axcut::syntax::statements::Substitute;
use mcode::syntax::Statement;

use crate::context::Context;
use crate::translating::{Translating, TranslatingState};

impl Translating for Substitute {
    type Target = Statement;

    /// This implementation rearranges the context. A new binding with the id of the old variable
    /// it replaces is the same variable, so reordering and dropping variables emit no code. Every
    /// other new binding, which in a program linearized by scc duplicates a variable, gets a copy
    /// of the value of its old variable. All copies happen simultaneously in one `let`.
    fn translate(&self, context: Context, state: &mut TranslatingState) -> Self::Target {
        let (context, copies) = context.substitute(&self.rearrange);
        let next = self.next.translate(context, state);
        if copies.is_empty() {
            next
        } else {
            Statement::Let {
                bindings: copies,
                next: Box::new(next),
            }
        }
    }
}

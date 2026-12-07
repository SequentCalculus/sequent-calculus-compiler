//! This module contains the translation of the [`Substitute`] statement.

use axcut::syntax::statements::Substitute;

use crate::renaming::Renaming;
use crate::translating::{Translating, TranslatingState};

impl Translating for Substitute {
    type Target = mcode::syntax::Statement;

    /// This implementation emits no code. It only rearranges the renaming, so each new binding
    /// refers to the mcode variable of the old variable it replaces. Dropped variables disappear
    /// from the renaming and duplicated variables share their mcode variable.
    fn translate(&self, rho: Renaming, state: &mut TranslatingState) -> Self::Target {
        let rho = rho.substitute(&self.rearrange);
        self.next.translate(rho, state)
    }
}

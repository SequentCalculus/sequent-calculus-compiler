//! This module contains the translation of the [`Unreachable`] statement.

use axcut::syntax::statements::Unreachable;
use mcode::syntax::Statement;

use crate::context::Context;
use crate::translating::{Translating, TranslatingState};

impl Translating for Unreachable {
    type Target = Statement;

    /// This implementation emits `undefined`, because the statement can never be reached, and
    /// reaching `undefined` is undefined behavior in mcode.
    fn translate(&self, _context: Context, _state: &mut TranslatingState) -> Self::Target {
        Statement::Undefined
    }
}

#[cfg(test)]
mod tests {
    use crate::translate_program;
    use axcut::syntax::Statement;
    use axcut::syntax::statements::Unreachable;
    use axcut_macros::{def, id, prog};
    use printer::Print;

    /// This test checks that `unreachable` becomes `undefined`.
    #[test]
    fn unreachable() {
        let main = def!(id!("main"), [], Statement::Unreachable(Unreachable));
        let program = translate_program(&prog!([main], [], 0));
        assert_eq!(program.check(), Ok(()));
        assert_eq!(
            program.print_to_string(None),
            "def main[] =\n    undefined\n"
        );
    }
}

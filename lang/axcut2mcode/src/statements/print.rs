//! This module contains the translation of the [`PrintI64`] statement.

use axcut::syntax::statements::PrintI64;
use mcode::syntax::{ExternClause, Statement, Value};

use crate::context::Context;
use crate::translating::{Translating, TranslatingState};

impl Translating for PrintI64 {
    type Target = Statement;

    /// This implementation outputs the value of the variable via
    /// `extern output(x, newline, () -> l)`, where `newline` is the word 1 for `println_i64` and
    /// 0 for `print_i64`. The remaining statement becomes the body of the fresh label `l`, which
    /// sees all variables because `extern` keeps them.
    fn translate(&self, context: Context, state: &mut TranslatingState) -> Self::Target {
        let argument = context.lookup(&self.var).into();
        let newline = Value::Word(u64::from(self.newline)).into();
        let target = state.emit_def("print", |state| self.next.translate(context, state));
        Statement::Extern {
            name: "output".to_string(),
            arguments: vec![argument, newline],
            clauses: vec![ExternClause {
                parameters: vec![],
                target,
            }],
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::translate_program;
    use axcut_macros::{bind, def, exit, id, print_i64, println_i64, prog};
    use printer::Print;

    /// This test checks that `print_i64` passes the newline flag 0 and `println_i64` the flag 1.
    #[test]
    fn newline_flag() {
        let cases = [
            (
                print_i64!(id!("x", 1), exit!(id!("x", 1))),
                "extern output(x_1, 0, () -> main_print)",
            ),
            (
                println_i64!(id!("x", 1), exit!(id!("x", 1))),
                "extern output(x_1, 1, () -> main_print)",
            ),
        ];
        for (print, expected) in cases {
            let main = def!(id!("main"), [bind!(id!("x", 1))], print);
            let program = translate_program(&prog!([main], [], 1));
            assert_eq!(program.check(), Ok(()));
            assert_eq!(program.defs[0].body.print_to_string(None), expected);
        }
    }
}

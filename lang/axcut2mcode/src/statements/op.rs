//! This module contains the translation of the [`Op`] statement.

use axcut::syntax::BinOp;
use axcut::syntax::statements::Op;
use mcode::syntax::{Operator, Statement};

use crate::context::Context;
use crate::names::variable;
use crate::translating::{Translating, TranslatingState};

impl Translating for Op {
    type Target = Statement;

    /// This implementation binds the variable to the result with `z = o x y`. The operands stay
    /// in the context. Division and remainder are signed like in AxCut.
    fn translate(&self, mut context: Context, state: &mut TranslatingState) -> Self::Target {
        let left = context.lookup(&self.fst).into();
        let right = context.lookup(&self.snd).into();
        let target = variable(&self.var);
        context.push(self.var.clone());
        Statement::Operation {
            target,
            operator: operator(&self.op),
            left,
            right,
            next: Box::new(self.next.translate(context, state)),
        }
    }
}

/// This function returns the mcode operator for an arithmetic operator of AxCut.
/// - `op` is the operator of AxCut.
fn operator(op: &BinOp) -> Operator {
    match op {
        BinOp::Sum => Operator::Add,
        BinOp::Sub => Operator::Sub,
        BinOp::Prod => Operator::Mul,
        BinOp::Div => Operator::Sdiv,
        BinOp::Rem => Operator::Srem,
    }
}

#[cfg(test)]
mod tests {
    use crate::translate_program;
    use axcut_macros::{bind, def, div, exit, id, prog, rem};
    use printer::Print;

    /// This test checks that division and remainder use the signed operators of mcode.
    #[test]
    fn signed_division() {
        let cases = [
            (
                div!(id!("x", 1), id!("y", 2), id!("z", 3), exit!(id!("z", 3))),
                "z_3 = sdiv x_1 y_2\nextern exit(z_3)",
            ),
            (
                rem!(id!("x", 1), id!("y", 2), id!("z", 3), exit!(id!("z", 3))),
                "z_3 = srem x_1 y_2\nextern exit(z_3)",
            ),
        ];
        for (op, expected) in cases {
            let main = def!(id!("main"), [bind!(id!("x", 1)), bind!(id!("y", 2))], op);
            let program = translate_program(&prog!([main], [], 3));
            assert_eq!(program.check(), Ok(()));
            assert_eq!(program.defs[0].body.print_to_string(None), expected);
        }
    }
}

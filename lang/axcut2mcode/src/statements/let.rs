//! This module contains the translation of the [`Let`] statement.

use axcut::syntax::statements::Let;
use mcode::syntax::{Statement, Value};

use crate::context::Context;
use crate::layout;
use crate::names::variable;
use crate::translating::{Translating, TranslatingState};

impl Translating for Let {
    type Target = Statement;

    /// This implementation allocates a block holding the tag of the xtor and the arguments, and
    /// binds the variable to it. The tag is the position of the xtor in its type declaration.
    /// The arguments at the end of the context are replaced by the variable.
    fn translate(&self, mut context: Context, state: &mut TranslatingState) -> Self::Target {
        let fields = context.pop_tail(&self.args.vars());
        let tag = self
            .ty
            .lookup_type_declaration(state.types)
            .xtor_position(&self.tag);
        let target = variable(&self.var);
        context.push(self.var.clone());
        layout::build_block(
            target,
            Value::Word(tag as u64).into(),
            fields,
            self.next.translate(context, state),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::translate_program;
    use axcut_macros::{bind, def, exit, id, letin, lit, prd, prog, ty, ty_decl, xtor_sig};
    use printer::Print;

    /// This test checks the tag, the size of the block, and the indices of the fields for an xtor
    /// without fields and an xtor with fields.
    #[test]
    fn blocks() {
        let ty_list = ty_decl!(
            id!("List"),
            [
                xtor_sig!(id!("Nil"), []),
                xtor_sig!(
                    id!("Cons"),
                    [bind!(id!("x")), bind!(id!("xs"), prd!(), ty!(id!("List")))]
                ),
            ]
        );
        let body = letin!(
            id!("ws", 2),
            ty!(id!("List")),
            id!("Nil"),
            [],
            letin!(
                id!("zs", 3),
                ty!(id!("List")),
                id!("Cons"),
                [
                    bind!(id!("x", 1)),
                    bind!(id!("ws", 2), prd!(), ty!(id!("List")))
                ],
                lit!(0, id!("r", 4), exit!(id!("r", 4)))
            )
        );
        let main = def!(id!("main"), [bind!(id!("x", 1))], body);
        let program = translate_program(&prog!([main], [ty_list], 4));
        assert_eq!(program.check(), Ok(()));
        assert_eq!(
            program.defs[0].body.print_to_string(None),
            "ws_2 = new 1\nset ws_2 0 0\nzs_3 = new 3\nset zs_3 0 1\n\
             set zs_3 1 x_1\nset zs_3 2 ws_2\n\
             let r_4 = 0\nextern exit(r_4)"
        );
    }
}

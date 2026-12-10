//! This module contains the translation of the [`Invoke`] statement.

use axcut::syntax::statements::Invoke;
use mcode::syntax::{Expression, Statement, Value};

use crate::context::Context;
use crate::layout;
use crate::translating::{Translating, TranslatingState};

impl Translating for Invoke {
    type Target = Statement;

    /// This implementation loads the method table from the block of the closure, fetches the
    /// function at the position of the xtor in the type declaration, and invokes it with the
    /// arguments and the block as the last argument. After linearization the context consists of
    /// the arguments followed by the closure.
    fn translate(&self, mut context: Context, state: &mut TranslatingState) -> Self::Target {
        let closure = context.pop(&self.var);
        let mut arguments: Vec<Expression> = context
            .variables()
            .into_iter()
            .map(Expression::from)
            .collect();
        let declaration = self.ty.lookup_type_declaration(state.types);
        let position = declaration.xtor_position(&self.tag);
        assert_eq!(
            declaration.xtors[position].args.bindings.len(),
            arguments.len(),
            "the context does not fit the parameters of {:?}",
            self.tag
        );
        arguments.push(closure.clone().into());

        let table = state.names.fresh_variable("t");
        let function = state.names.fresh_variable("h");
        layout::load_word0(
            table.clone(),
            &closure,
            Statement::Fetch {
                target: function.clone(),
                constant: table.into(),
                index: Value::Word(position as u64).into(),
                next: Box::new(Statement::Invoke {
                    callee: function.into(),
                    arguments,
                }),
            },
        )
    }
}

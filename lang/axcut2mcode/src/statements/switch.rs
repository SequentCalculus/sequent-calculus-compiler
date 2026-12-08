//! This module contains the translation of the [`Switch`] statement.

use axcut::syntax::statements::Switch;
use mcode::syntax::{Label, Statement, Variable};

use crate::layout;
use crate::renaming::Renaming;
use crate::translating::{Translating, TranslatingState};

impl Translating for Switch {
    type Target = Statement;

    /// This implementation loads the tag from the block and selects the label of the matching
    /// clause with `switch t(...)`. The labels are in the order of the xtors in the type
    /// declaration, so the tag selects the right one, whatever the order of the clauses. Each
    /// clause becomes the body of a fresh label, which loads the fields into fresh variables. The
    /// block is consumed in AxCut, but its mcode variable is still visible in the labels, because
    /// `switch` keeps all variables. A type without xtors has no values, so a switch without
    /// clauses can never be reached and becomes `undefined`, as mcode has no switch without
    /// labels.
    fn translate(&self, mut rho: Renaming, state: &mut TranslatingState) -> Self::Target {
        if self.clauses.is_empty() {
            return Statement::Undefined;
        }
        let block = rho.pop(&self.var);
        let tag = state.names.fresh_variable("t");
        let declaration = self.ty.lookup_type_declaration(state.types);
        let targets: Vec<Label> = declaration
            .xtors
            .iter()
            .map(|xtor| {
                let clause = self
                    .clauses
                    .iter()
                    .find(|clause| clause.xtor == xtor.name)
                    .unwrap_or_else(|| panic!("there is no clause for xtor {}", xtor.name.name));
                state.emit_def(&xtor.name.name, |state| {
                    let mut rho = rho.clone();
                    let fields: Vec<Variable> = clause
                        .context
                        .bindings
                        .iter()
                        .map(|binding| {
                            let field = state.names.fresh_variable(&binding.var.name);
                            rho.push(binding.var.clone(), field.clone());
                            field
                        })
                        .collect();
                    layout::load_fields(&block, fields, clause.body.translate(rho, state))
                })
            })
            .collect();
        layout::load_word0(
            tag.clone(),
            &block,
            Statement::Switch {
                scrutinee: tag.into(),
                targets,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::translate_program;
    use axcut_macros::{
        bind, clause, def, exit, id, lit, prd, prog, switch, ty, ty_decl, xtor_sig,
    };
    use printer::Print;

    /// This test checks that the labels are in the order of the type declaration although the
    /// clauses are not, that the fields are loaded from the right indices, and that a clause
    /// without fields does not need the block.
    #[test]
    fn clauses() {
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
        let body = switch!(
            id!("xs", 1),
            ty!(id!("List")),
            [
                clause!(
                    id!("Cons"),
                    [
                        bind!(id!("y", 2)),
                        bind!(id!("ys", 3), prd!(), ty!(id!("List")))
                    ],
                    exit!(id!("y", 2))
                ),
                clause!(id!("Nil"), [], lit!(0, id!("r", 4), exit!(id!("r", 4)))),
            ]
        );
        let main = def!(
            id!("main"),
            [bind!(id!("xs", 1), prd!(), ty!(id!("List")))],
            body
        );
        let program = translate_program(&prog!([main], [ty_list], 4));
        assert_eq!(program.check(), Ok(()));
        assert_eq!(
            program.print_to_string(None),
            "def main[xs] =\n    t = get xs 0\n    switch t(main_Nil, main_Cons)\n\n\
             def main_Nil[] =\n    let r = 0\n    extern exit(r)\n\n\
             def main_Cons[xs] =\n    y = get xs 1\n    ys = get xs 2\n    extern exit(y)\n"
        );
    }

    /// This test checks that a switch without clauses becomes `undefined`.
    #[test]
    fn no_clauses() {
        let ty_void = ty_decl!(id!("Void"), []);
        let body = switch!(id!("v", 1), ty!(id!("Void")), []);
        let main = def!(
            id!("main"),
            [bind!(id!("v", 1), prd!(), ty!(id!("Void")))],
            body
        );
        let program = translate_program(&prog!([main], [ty_void], 1));
        assert_eq!(program.check(), Ok(()));
        assert_eq!(
            program.print_to_string(None),
            "def main[v] =\n    undefined\n"
        );
    }
}

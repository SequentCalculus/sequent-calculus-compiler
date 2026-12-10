//! This module contains the translation of the [`Create`] statement.

use axcut::syntax::Identifier;
use axcut::syntax::statements::{Clause, Create};
use mcode::syntax::{ConstantName, Fun, FunctionName, Statement, Val, Value, Variable};

use crate::context::Context;
use crate::layout;
use crate::names::variable;
use crate::translating::{Translating, TranslatingState};

impl Translating for Create {
    type Target = Statement;

    /// This implementation allocates a block holding the method table and the environment of the
    /// closure, and binds the variable to it. The environment at the end of the context is
    /// replaced by the variable. A closure without clauses can never be invoked and gets no
    /// method table, because a constant block must not be empty, so word 0 of its block stays
    /// undefined.
    fn translate(&self, mut context: Context, state: &mut TranslatingState) -> Self::Target {
        let environment = self
            .context
            .as_ref()
            .expect(
                "the environment of the closure is not annotated, so the program is not linearized",
            )
            .vars();
        let fields = context.pop_tail(&environment);
        let target = variable(&self.var);
        let word0 = if self.clauses.is_empty() {
            Value::Undefined
        } else {
            Value::Constant(emit_table(self, &environment, state))
        };

        context.push(self.var.clone());
        layout::build_block(
            target,
            word0.into(),
            fields,
            self.next.translate(context, state),
        )
    }
}

/// This function emits the method table of a closure and returns its name. The method table is a
/// constant block with one function per clause, in the order of the xtors in the type declaration,
/// so `invoke` finds the function at the position of the xtor.
/// - `create` is the creation of the closure.
/// - `environment` are the variables of the environment of the closure.
/// - `state` is the state of the translation.
fn emit_table(
    create: &Create,
    environment: &[Identifier],
    state: &mut TranslatingState,
) -> ConstantName {
    let table = state
        .names
        .fresh_constant(&format!("{}_{}", state.prefix, create.var.name));
    // the constant block is placed before those emitted for the clauses
    let position = state.vals.len();
    let declaration = create.ty.lookup_type_declaration(state.types);
    let functions = declaration
        .xtors
        .iter()
        .map(|xtor| {
            let clause = create
                .clauses
                .iter()
                .find(|clause| clause.xtor == xtor.name)
                .unwrap_or_else(|| panic!("there is no clause for xtor {}", xtor.name.name));
            let name = state
                .names
                .fresh_function(&format!("{}_{}", table.0, xtor.name.name));
            emit_function(name.clone(), clause, environment, state);
            Value::Function(name)
        })
        .collect();
    state.vals.insert(
        position,
        Val {
            name: table.clone(),
            values: functions,
        },
    );
    table
}

/// This function emits the function for a clause of a closure together with the label at which it
/// continues. The function takes the parameters of the clause and, as its last parameter, the block
/// of the closure, from which the label loads the environment into the variables of the
/// environment before the body of the clause. This is necessary, because `invoke` keeps no other
/// variable than the parameters. The names emitted for the body are prefixed with the name of the
/// function.
/// - `name` is the name of the function.
/// - `clause` is the clause.
/// - `environment` are the variables of the environment of the closure.
/// - `state` is the state of the translation.
fn emit_function(
    name: FunctionName,
    clause: &Clause,
    environment: &[Identifier],
    state: &mut TranslatingState,
) {
    // the function is placed before those emitted for its body
    let position = state.funs.len();
    let outer_prefix = std::mem::replace(&mut state.prefix, name.0.clone());

    let mut context = Context::default();
    let mut parameters: Vec<Variable> = clause
        .context
        .bindings
        .iter()
        .map(|binding| {
            context.push(binding.var.clone());
            variable(&binding.var)
        })
        .collect();
    let closure = state.names.fresh_variable("self");
    parameters.push(closure.clone());
    let target = state.emit_def("body", |state| {
        let fields: Vec<Variable> = environment
            .iter()
            .map(|var| {
                context.push(var.clone());
                variable(var)
            })
            .collect();
        layout::load_fields(&closure, fields, clause.body.translate(context, state))
    });

    state.prefix = outer_prefix;
    state.funs.insert(
        position,
        Fun {
            name,
            parameters,
            target,
        },
    );
}

#[cfg(test)]
mod tests {
    use crate::translate_program;
    use axcut_macros::{
        bind, clause, cns, create, def, exit, id, invoke, lit, prog, substitute, sum, ty, ty_decl,
        xtor_sig,
    };
    use printer::Print;

    /// This test checks a closure with an environment and two methods, whose clauses are not in
    /// the order of the type declaration. The method table follows the type declaration, and each
    /// function loads the environment from its last parameter into the variables of the
    /// environment.
    #[test]
    fn closure_with_environment() {
        let ty_cont = ty_decl!(
            id!("Cont"),
            [
                xtor_sig!(id!("Ret"), [bind!(id!("r"))]),
                xtor_sig!(id!("Err"), [bind!(id!("e"))])
            ]
        );
        let body = create!(
            id!("k", 2),
            ty!(id!("Cont")),
            [bind!(id!("a", 1))],
            [
                clause!(id!("Err"), [bind!(id!("e", 3))], exit!(id!("e", 3))),
                clause!(
                    id!("Ret"),
                    [bind!(id!("r", 4))],
                    sum!(id!("r", 4), id!("a", 1), id!("s", 5), exit!(id!("s", 5)))
                ),
            ],
            lit!(
                5,
                id!("x", 6),
                substitute!(
                    [
                        (bind!(id!("x", 6)), id!("x", 6)),
                        (bind!(id!("k", 2), cns!(), ty!(id!("Cont"))), id!("k", 2)),
                    ],
                    invoke!(id!("k", 2), id!("Err"), ty!(id!("Cont")), [])
                )
            )
        );
        let main = def!(id!("main"), [bind!(id!("a", 1))], body);
        let program = translate_program(&prog!([main], [ty_cont], 6));
        assert_eq!(program.check(), Ok(()));
        assert_eq!(
            program.print_to_string(None),
            "def main[a_1] =\n    k_2 = new 2\n    set k_2 0 main_k\n    set k_2 1 a_1\n    \
             let x_6 = 5\n    t_9 = get k_2 0\n    h_10 = fetch t_9 1\n    \
             invoke h_10(x_6, k_2)\n\n\
             def main_k_Ret_body[r_4, self_7] =\n    a_1 = get self_7 1\n    \
             s_5 = add r_4 a_1\n    extern exit(s_5)\n\n\
             def main_k_Err_body[e_3, self_8] =\n    a_1 = get self_8 1\n    extern exit(e_3)\n\n\
             fun main_k_Ret(r_4, self_7) = main_k_Ret_body\n\n\
             fun main_k_Err(e_3, self_8) = main_k_Err_body\n\n\
             val main_k = main_k_Ret, main_k_Err\n"
        );
    }

    /// This test checks a closure without an environment, whose block only holds the method table
    /// and whose function does not need the block.
    #[test]
    fn closure_without_environment() {
        let ty_cont = ty_decl!(id!("Cont"), [xtor_sig!(id!("Ret"), [bind!(id!("r"))])]);
        let body = create!(
            id!("k", 1),
            ty!(id!("Cont")),
            [],
            [clause!(
                id!("Ret"),
                [bind!(id!("r", 2))],
                exit!(id!("r", 2))
            )],
            lit!(
                7,
                id!("x", 3),
                substitute!(
                    [
                        (bind!(id!("x", 3)), id!("x", 3)),
                        (bind!(id!("k", 1), cns!(), ty!(id!("Cont"))), id!("k", 1)),
                    ],
                    invoke!(id!("k", 1), id!("Ret"), ty!(id!("Cont")), [])
                )
            )
        );
        let main = def!(id!("main"), [], body);
        let program = translate_program(&prog!([main], [ty_cont], 3));
        assert_eq!(program.check(), Ok(()));
        assert_eq!(
            program.print_to_string(None),
            "def main[] =\n    k_1 = new 1\n    set k_1 0 main_k\n    let x_3 = 7\n    \
             t_5 = get k_1 0\n    h_6 = fetch t_5 0\n    invoke h_6(x_3, k_1)\n\n\
             def main_k_Ret_body[r_2] =\n    extern exit(r_2)\n\n\
             fun main_k_Ret(r_2, self_4) = main_k_Ret_body\n\n\
             val main_k = main_k_Ret\n"
        );
    }

    /// This test checks a closure without clauses, which gets no method table, so word 0 of its
    /// block stays undefined.
    #[test]
    fn closure_without_clauses() {
        let ty_void = ty_decl!(id!("Void"), []);
        let body = create!(
            id!("k", 2),
            ty!(id!("Void")),
            [bind!(id!("a", 1))],
            [],
            lit!(0, id!("r", 3), exit!(id!("r", 3)))
        );
        let main = def!(id!("main"), [bind!(id!("a", 1))], body);
        let program = translate_program(&prog!([main], [ty_void], 3));
        assert_eq!(program.check(), Ok(()));
        assert_eq!(
            program.print_to_string(None),
            "def main[a_1] =\n    k_2 = new 2\n    set k_2 0 undefined\n    set k_2 1 a_1\n    \
             let r_3 = 0\n    extern exit(r_3)\n"
        );
    }
}

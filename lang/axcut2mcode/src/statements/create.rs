//! This module contains the translation of the [`Create`] statement.

use axcut::syntax::Identifier;
use axcut::syntax::statements::{Clause, Create};
use mcode::syntax::{ConstantName, Fun, FunctionName, Statement, Val, Value, Variable};

use crate::layout;
use crate::renaming::Renaming;
use crate::translating::{Translating, TranslatingState};

impl Translating for Create {
    type Target = Statement;

    /// This implementation allocates a block holding the method table and the environment of the
    /// closure, and binds a fresh variable to it. The environment at the end of the context is
    /// replaced by the new variable. A closure without clauses can never be invoked and gets no
    /// method table, because a constant block must not be empty, so word 0 of its block stays
    /// undefined.
    fn translate(&self, mut rho: Renaming, state: &mut TranslatingState) -> Self::Target {
        let environment = self
            .context
            .as_ref()
            .expect(
                "the environment of the closure is not annotated, so the program is not linearized",
            )
            .vars();
        let fields = rho.pop_tail(&environment);
        let target = state.names.fresh_variable(&self.var.name);
        let word0 = if self.clauses.is_empty() {
            Value::Undefined
        } else {
            Value::Constant(emit_table(self, &environment, state))
        };

        rho.push(self.var.clone(), target.clone());
        layout::build_block(
            target,
            word0.into(),
            fields,
            self.next.translate(rho, state),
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
/// of the closure, from which the label loads the environment before the body of the clause. The
/// body has its own scope for the variables, because `invoke` starts with no variables but the
/// parameters, and the names emitted for the body are prefixed with the name of the function.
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
    let outer_scope = state.names.enter_function();

    let mut rho = Renaming::default();
    let mut parameters: Vec<Variable> = clause
        .context
        .bindings
        .iter()
        .map(|binding| {
            let parameter = state.names.fresh_variable(&binding.var.name);
            rho.push(binding.var.clone(), parameter.clone());
            parameter
        })
        .collect();
    let closure = state.names.fresh_variable("self");
    parameters.push(closure.clone());
    let target = state.emit_def("body", |state| {
        let fields: Vec<Variable> = environment
            .iter()
            .map(|var| {
                let field = state.names.fresh_variable(&var.name);
                rho.push(var.clone(), field.clone());
                field
            })
            .collect();
        layout::load_fields(&closure, fields, clause.body.translate(rho, state))
    });

    state.names.leave_function(outer_scope);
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
    /// the order of the type declaration. The method table follows the type declaration, each
    /// function loads the environment from its last parameter, and the variables of the functions
    /// do not collide with those of the enclosing top-level definition.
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
            "def main[a] =\n    k = new 2\n    set k 0 main_k\n    set k 1 a\n    let x = 5\n    \
             t = get k 0\n    h = fetch t 1\n    invoke h(x, k)\n\n\
             def main_k_Ret_body[r, self] =\n    a = get self 1\n    s = add r a\n    extern exit(s)\n\n\
             def main_k_Err_body[e, self] =\n    a = get self 1\n    extern exit(e)\n\n\
             fun main_k_Ret(r, self) = main_k_Ret_body\n\n\
             fun main_k_Err(e, self) = main_k_Err_body\n\n\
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
            "def main[] =\n    k = new 1\n    set k 0 main_k\n    let x = 7\n    \
             t = get k 0\n    h = fetch t 0\n    invoke h(x, k)\n\n\
             def main_k_Ret_body[r] =\n    extern exit(r)\n\n\
             fun main_k_Ret(r, self) = main_k_Ret_body\n\n\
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
            "def main[a] =\n    k = new 2\n    set k 0 undefined\n    set k 1 a\n    \
             let r = 0\n    extern exit(r)\n"
        );
    }
}

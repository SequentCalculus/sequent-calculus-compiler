//! This module contains the translation of a whole [AxCut](axcut) program into [mcode](mcode).

use axcut::syntax::statements::Clause;
use axcut::syntax::{Identifier, Prog, Statement};
use mcode::syntax::{Def, Label, Program};

use crate::context::Context;
use crate::names::{Names, variable};
use crate::translating::{Translating, TranslatingState};

use std::collections::HashMap;

/// This function translates a linearized AxCut program into mcode. Each top-level definition
/// becomes a label whose parameters are the variables of its context. The first top-level
/// definition becomes the first label, so it is the entry point and its parameters are bound to
/// the arguments of the host. The labels emitted for parts of the bodies follow after the
/// top-level definitions.
/// - `program` is the linearized AxCut program.
pub fn translate_program(program: &Prog) -> Program {
    // the names of all variables are taken before any other name is generated
    let mut variables = Vec::new();
    for def in &program.defs {
        variables.extend(def.context.vars());
        bound_variables(&def.body, &mut variables);
    }
    let mut state = TranslatingState {
        types: &program.types,
        names: Names::new(&variables, program.max_id),
        defines: HashMap::new(),
        prefix: String::new(),
        label_parameters: HashMap::new(),
        emitted_defs: Vec::new(),
        funs: Vec::new(),
        vals: Vec::new(),
    };

    // The labels and parameters of all top-level definitions are needed before translating the
    // bodies, because a call can jump forward.
    let labels: Vec<Label> = program
        .defs
        .iter()
        .map(|def| {
            let label = state.names.fresh_label(&def.name.name);
            state.defines.insert(def.name.clone(), label.clone());
            state.label_parameters.insert(
                label.clone(),
                def.context.vars().iter().map(variable).collect(),
            );
            label
        })
        .collect();

    let mut defs = Vec::with_capacity(program.defs.len());
    for (def, label) in program.defs.iter().zip(labels) {
        state.prefix = label.0.clone();
        let parameters = state.label_parameters[&label].clone();
        let body = def
            .body
            .translate(Context::new(def.context.vars()), &mut state);
        defs.push(Def {
            label,
            parameters,
            body,
        });
    }
    defs.append(&mut state.emitted_defs);

    Program {
        defs,
        funs: state.funs,
        vals: state.vals,
    }
}

/// This function collects the variables bound in a statement.
/// - `statement` is the statement.
/// - `variables` is the list to which the variables are added.
fn bound_variables(statement: &Statement, variables: &mut Vec<Identifier>) {
    match statement {
        Statement::Substitute(substitute) => {
            variables.extend(substitute.rearrange.iter().map(|(new, _)| new.var.clone()));
            bound_variables(&substitute.next, variables);
        }
        Statement::Let(r#let) => {
            variables.push(r#let.var.clone());
            bound_variables(&r#let.next, variables);
        }
        Statement::Create(create) => {
            variables.push(create.var.clone());
            clause_variables(&create.clauses, variables);
            bound_variables(&create.next, variables);
        }
        Statement::Switch(switch) => clause_variables(&switch.clauses, variables),
        Statement::Literal(literal) => {
            variables.push(literal.var.clone());
            bound_variables(&literal.next, variables);
        }
        Statement::Op(op) => {
            variables.push(op.var.clone());
            bound_variables(&op.next, variables);
        }
        Statement::PrintI64(print) => bound_variables(&print.next, variables),
        Statement::IfC(ifc) => {
            bound_variables(&ifc.thenc, variables);
            bound_variables(&ifc.elsec, variables);
        }
        Statement::Call(_)
        | Statement::Invoke(_)
        | Statement::Exit(_)
        | Statement::Unreachable(_) => {}
    }
}

/// This function collects the variables bound in clauses, i.e., their parameters and the
/// variables bound in their bodies.
/// - `clauses` are the clauses.
/// - `variables` is the list to which the variables are added.
fn clause_variables(clauses: &[Clause], variables: &mut Vec<Identifier>) {
    for clause in clauses {
        variables.extend(clause.context.vars());
        bound_variables(&clause.body, variables);
    }
}

#[cfg(test)]
mod tests {
    use super::translate_program;
    use axcut_macros::{bind, def, exit, id, lit, prog, substitute};
    use printer::Print;

    /// This test checks that a negative literal becomes a word in two's complement.
    #[test]
    fn negative_literal() {
        let main = def!(id!("main"), [], lit!(-1, id!("x", 1), exit!(id!("x", 1))));
        let program = translate_program(&prog!([main], [], 1));

        let expected = "\
def main[] =
    let x_1 = 18446744073709551615
    extern exit(x_1)
";
        assert_eq!(program.check(), Ok(()));
        assert_eq!(program.print_to_string(None), expected);
    }

    /// This test checks that a `substitute` emits code only for the duplicate `y` of `x`, which
    /// gets a copy, while the kept `x` and the dropped `d` need no code.
    #[test]
    fn substitute_copies_duplicates() {
        let main = def!(
            id!("main"),
            [bind!(id!("x", 1)), bind!(id!("d", 2))],
            substitute!(
                [
                    (bind!(id!("x", 1)), id!("x", 1)),
                    (bind!(id!("y", 3)), id!("x", 1))
                ],
                lit!(5, id!("z", 4), exit!(id!("y", 3)))
            )
        );
        let program = translate_program(&prog!([main], [], 4));

        let expected = "\
def main[x_1, d_2] =
    let y_3 = x_1
    let z_4 = 5
    extern exit(y_3)
";
        assert_eq!(program.check(), Ok(()));
        assert_eq!(program.print_to_string(None), expected);
    }
}

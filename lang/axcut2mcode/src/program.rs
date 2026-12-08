//! This module contains the translation of a whole [AxCut](axcut) program into [mcode](mcode).

use axcut::syntax::Prog;
use mcode::syntax::{Def, Label, Program, Variable};

use crate::names::Names;
use crate::renaming::Renaming;
use crate::translating::{Translating, TranslatingState};

use std::collections::HashMap;

/// This function translates a linearized AxCut program into mcode. Each top-level definition
/// becomes a label whose parameters hold the values of its context. The first top-level
/// definition becomes the first label, so it is the entry point and its parameters are bound to
/// the arguments of the host. The labels emitted for parts of the bodies follow after the
/// top-level definitions.
/// - `program` is the linearized AxCut program.
pub fn translate_program(program: &Prog) -> Program {
    let mut state = TranslatingState {
        types: &program.types,
        names: Names::new(),
        defines: HashMap::new(),
        current_define: Label(String::new()),
        label_parameters: HashMap::new(),
        emitted_defs: Vec::new(),
        funs: Vec::new(),
        vals: Vec::new(),
    };

    // The labels and parameters of all top-level definitions are needed before translating the
    // bodies, because a call can jump forward. The labels come first, so the parameters avoid
    // them.
    let labels: Vec<Label> = program
        .defs
        .iter()
        .map(|def| {
            let label = state.names.fresh_label(&def.name.name);
            state.defines.insert(def.name.clone(), label.clone());
            label
        })
        .collect();
    let parameters: Vec<Vec<Variable>> = program
        .defs
        .iter()
        .zip(&labels)
        .map(|(def, label)| {
            state.names.enter_definition(&[]);
            let parameters: Vec<Variable> = def
                .context
                .bindings
                .iter()
                .map(|binding| state.names.fresh_variable(&binding.var.name))
                .collect();
            state
                .label_parameters
                .insert(label.clone(), parameters.clone());
            parameters
        })
        .collect();

    let mut defs = Vec::with_capacity(program.defs.len());
    for ((def, label), parameters) in program.defs.iter().zip(labels).zip(parameters) {
        state.names.enter_definition(&parameters);
        state.current_define = label.clone();
        let rho = Renaming::new(
            def.context
                .vars()
                .into_iter()
                .zip(parameters.clone())
                .collect(),
        );
        let body = def.body.translate(rho, &mut state);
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
    let x = 18446744073709551615
    extern exit(x)
";
        assert_eq!(program.check(), Ok(()));
        assert_eq!(program.print_to_string(None), expected);
    }

    /// This test checks that a `substitute` emits no code: the duplicate `y` of `x` refers to the
    /// same mcode variable, the dropped `d` disappears, and a later variable with the name `x`
    /// gets a fresh name because `x` is already taken in this top-level definition.
    #[test]
    fn substitute_renames_without_code() {
        let main = def!(
            id!("main"),
            [bind!(id!("x", 1)), bind!(id!("d", 2))],
            substitute!(
                [
                    (bind!(id!("y", 3)), id!("x", 1)),
                    (bind!(id!("x", 4)), id!("x", 1))
                ],
                lit!(5, id!("x", 5), exit!(id!("y", 3)))
            )
        );
        let program = translate_program(&prog!([main], [], 5));

        let expected = "\
def main[x, d] =
    let x_2 = 5
    extern exit(x)
";
        assert_eq!(program.check(), Ok(()));
        assert_eq!(program.print_to_string(None), expected);
    }
}

//! This module contains the translation of the [`Call`] statement.

use axcut::syntax::statements::Call;
use mcode::syntax::Statement;

use crate::context::Context;
use crate::translating::{Translating, TranslatingState};

impl Translating for Call {
    type Target = Statement;

    /// This implementation jumps to the label of the called top-level definition. After
    /// linearization the context fits the parameters of the callee positionally, so a
    /// simultaneous `let` first moves the values into the parameters. Pairs in which a value
    /// already is in its parameter are left out, and the `let` is left out if no pair remains.
    fn translate(&self, context: Context, state: &mut TranslatingState) -> Self::Target {
        let target = state
            .defines
            .get(&self.label)
            .unwrap_or_else(|| panic!("top-level definition {:?} is not declared", self.label))
            .clone();
        let parameters = &state.label_parameters[&target];
        let arguments = context.variables();
        assert_eq!(
            parameters.len(),
            arguments.len(),
            "the context does not fit the parameters of {:?}",
            self.label
        );

        let bindings: Vec<_> = parameters
            .iter()
            .zip(arguments)
            .filter(|(parameter, argument)| *parameter != argument)
            .map(|(parameter, argument)| (parameter.clone(), argument.into()))
            .collect();
        let jump = Statement::Jump { target };
        if bindings.is_empty() {
            jump
        } else {
            Statement::Let {
                bindings,
                next: Box::new(jump),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::translate_program;
    use axcut_macros::{bind, call, def, id, prog, substitute};
    use printer::Print;

    /// This test checks a call of a top-level definition to itself with the last two values
    /// swapped. The `let` has to swap them simultaneously and leaves out the first value, which
    /// already is in its parameter.
    #[test]
    fn call_swaps_simultaneously() {
        let body = substitute!(
            [
                (bind!(id!("a", 1)), id!("a", 1)),
                (bind!(id!("c", 3)), id!("c", 3)),
                (bind!(id!("b", 2)), id!("b", 2))
            ],
            call!(id!("f"), [])
        );
        let f = def!(
            id!("f"),
            [bind!(id!("a", 1)), bind!(id!("b", 2)), bind!(id!("c", 3))],
            body
        );
        let program = translate_program(&prog!([f], [], 3));

        let expected = "\
def f[a_1, b_2, c_3] =
    let b_2 = c_3, c_3 = b_2
    jump f
";
        assert_eq!(program.check(), Ok(()));
        assert_eq!(program.print_to_string(None), expected);
    }
}

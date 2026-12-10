//! This module contains the translation of the [`IfC`] statement.

use axcut::syntax::statements::IfC;
use axcut::syntax::statements::ifc::IfSort;
use mcode::syntax::{Expression, Operator, Statement, Value};

use crate::context::Context;
use crate::translating::{Translating, TranslatingState};

/// This struct describes how a comparison of AxCut is computed in mcode. The condition is either
/// the comparison itself or its negation, and in the latter case the labels are swapped.
struct Comparison {
    /// The operator computing the condition
    operator: Operator,
    /// Whether the condition is the negation of the comparison
    negated: bool,
}

/// This function returns how a comparison of AxCut is computed in mcode. The operators `equ`,
/// `slt`, and `sgt` compute `==`, `<`, and `>`, and `!=`, `>=`, `<=` are computed as their
/// negations. The operands keep their order. The comparisons are signed like in AxCut.
/// - `sort` is the comparison of AxCut.
fn comparison(sort: IfSort) -> Comparison {
    let (operator, negated) = match sort {
        IfSort::Equal => (Operator::Equ, false),
        IfSort::NotEqual => (Operator::Equ, true),
        IfSort::Less => (Operator::Slt, false),
        IfSort::GreaterOrEqual => (Operator::Slt, true),
        IfSort::Greater => (Operator::Sgt, false),
        IfSort::LessOrEqual => (Operator::Sgt, true),
    };
    Comparison { operator, negated }
}

impl Translating for IfC {
    type Target = Statement;

    /// This implementation computes the condition `c = o x y` as a word 0 or 1 and selects one
    /// of two fresh labels with `switch c(...)`. Both branches become the bodies of these labels
    /// and see all variables, because `switch` keeps them. Without a second variable the first
    /// one is compared to the word 0.
    fn translate(&self, context: Context, state: &mut TranslatingState) -> Self::Target {
        let fst: Expression = context.lookup(&self.fst).into();
        let snd: Expression = match &self.snd {
            Some(snd) => context.lookup(snd).into(),
            None => Value::Word(0).into(),
        };
        let condition = state.names.fresh_variable("c");
        let then_label =
            state.emit_def("then", |state| self.thenc.translate(context.clone(), state));
        let else_label = state.emit_def("else", |state| self.elsec.translate(context, state));

        let comparison = comparison(self.sort);
        // the word 1 selects the second label
        let targets = if comparison.negated {
            vec![then_label, else_label]
        } else {
            vec![else_label, then_label]
        };
        Statement::Operation {
            target: condition.clone(),
            operator: comparison.operator,
            left: fst,
            right: snd,
            next: Box::new(Statement::Switch {
                scrutinee: condition.into(),
                targets,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::translate_program;
    use axcut::syntax::statements::ifc::IfSort;
    use axcut::syntax::statements::{IfC, Statement};
    use axcut_macros::{bind, def, exit, id, prog};
    use printer::Print;

    use std::rc::Rc;

    /// This function translates `if x o y { exit x } else { exit y }` and returns the printed body
    /// of the top-level definition.
    /// - `sort` is the comparison `o`.
    /// - `with_snd` is whether `x` is compared to `y` or to 0.
    fn translate_if(sort: IfSort, with_snd: bool) -> String {
        let ifc = IfC {
            sort,
            fst: id!("x", 1),
            snd: with_snd.then(|| id!("y", 2)),
            thenc: Rc::new(Statement::from(exit!(id!("x", 1)))),
            elsec: Rc::new(Statement::from(exit!(id!("y", 2)))),
        };
        let main = def!(id!("main"), [bind!(id!("x", 1)), bind!(id!("y", 2))], ifc);
        let program = translate_program(&prog!([main], [], 2));
        assert_eq!(program.check(), Ok(()));
        program.defs[0].body.print_to_string(None)
    }

    /// This test checks the operator, the order of the operands, and the order of the labels for
    /// each comparison.
    #[test]
    fn comparisons() {
        let cases = [
            (
                IfSort::Equal,
                "c_3 = equ x_1 y_2\nswitch c_3(main_else, main_then)",
            ),
            (
                IfSort::NotEqual,
                "c_3 = equ x_1 y_2\nswitch c_3(main_then, main_else)",
            ),
            (
                IfSort::Less,
                "c_3 = slt x_1 y_2\nswitch c_3(main_else, main_then)",
            ),
            (
                IfSort::GreaterOrEqual,
                "c_3 = slt x_1 y_2\nswitch c_3(main_then, main_else)",
            ),
            (
                IfSort::Greater,
                "c_3 = sgt x_1 y_2\nswitch c_3(main_else, main_then)",
            ),
            (
                IfSort::LessOrEqual,
                "c_3 = sgt x_1 y_2\nswitch c_3(main_then, main_else)",
            ),
        ];
        for (sort, expected) in cases {
            assert_eq!(translate_if(sort, true), expected, "{sort:?}");
        }
    }

    /// This test checks that a comparison without a second variable compares to the word 0.
    #[test]
    fn compare_to_zero() {
        assert_eq!(
            translate_if(IfSort::Greater, false),
            "c_3 = sgt x_1 0\nswitch c_3(main_else, main_then)"
        );
    }
}

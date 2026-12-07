//! This module defines the statements of mcode.

use std::collections::BTreeSet;

use printer::tokens::EQ;
use printer::{Alloc, Builder, DocAllocator, Print, PrintCfg, theme::ThemeExt};

use super::expressions::{Expression, Operator};
use super::names::{Label, Variable};
use super::printing::{comma_separated, comma_separated_docs};

/// This struct defines a clause of an `extern` statement, written `(x, ...) -> l`. If the world
/// continues the program with this clause, the results are bound positionally to the parameters
/// and execution continues at the target label. All other variables are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternClause {
    /// The variables to which the results are bound
    pub parameters: Vec<Variable>,
    /// The label at which execution continues
    pub target: Label,
}

/// This enum defines the statements of mcode. A statement is a sequence of instructions, each of
/// which contains the remaining statement in `next`. The sequence ends in one of the terminators
/// `jump`, `switch`, `invoke`, `extern`, or `undefined`. The terminators `jump`, `switch`, and
/// `extern` keep all variables, while `invoke` binds the parameters of the function and keeps no
/// other variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    /// An operation `target = operator left right; next`.
    Operation {
        target: Variable,
        operator: Operator,
        left: Expression,
        right: Expression,
        next: Box<Statement>,
    },
    /// A read from a constant block `target = fetch constant index; next`.
    Fetch {
        target: Variable,
        constant: Expression,
        index: Expression,
        next: Box<Statement>,
    },
    /// An allocation `target = new size; next` of a heap block with `size` words, each initialized
    /// with the undefined value.
    New {
        target: Variable,
        size: Expression,
        next: Box<Statement>,
    },
    /// A read from a heap block `target = get reference index; next`.
    Get {
        target: Variable,
        reference: Expression,
        index: Expression,
        next: Box<Statement>,
    },
    /// A write to a heap block `set reference index value; next`.
    Set {
        reference: Expression,
        index: Expression,
        value: Expression,
        next: Box<Statement>,
    },
    /// A deallocation `delete reference size; next` of a heap block with exactly `size` words.
    Delete {
        reference: Expression,
        size: Expression,
        next: Box<Statement>,
    },
    /// A null check `target = check reference; next`, which yields 1 for a reference to a heap
    /// block and 0 for `null`.
    Check {
        target: Variable,
        reference: Expression,
        next: Box<Statement>,
    },
    /// A simultaneous binding `let x = e, ...; next`. The targets must be distinct.
    Let {
        bindings: Vec<(Variable, Expression)>,
        next: Box<Statement>,
    },
    /// A direct jump `jump target`.
    Jump { target: Label },
    /// An indexed jump `switch scrutinee(l, ...)`. The word selects the label, an index out of
    /// range is undefined behavior.
    Switch {
        scrutinee: Expression,
        targets: Vec<Label>,
    },
    /// An indirect jump `invoke callee(e, ...)` to a function with positional arguments.
    Invoke {
        callee: Expression,
        arguments: Vec<Expression>,
    },
    /// An interaction with the world `extern name(e, ..., (x, ...) -> l, ...)`. Which names
    /// exist is not part of mcode, the specification interprets `exit`, `output`, and `input`.
    Extern {
        name: String,
        arguments: Vec<Expression>,
        clauses: Vec<ExternClause>,
    },
    /// Undefined behavior, written `undefined`.
    Undefined,
}

impl Statement {
    /// This function computes the free variables of the statement. Binding instructions remove
    /// their targets from the free variables of the remaining statement. Since `jump`, `switch`,
    /// and `extern` keep all variables, they need the parameters of their target labels, i.e.,
    /// the free variables of the target bodies. An `extern` clause binds its own parameters
    /// before it continues at its label. An `invoke` only needs its callee and arguments.
    /// - `label_parameters` returns the parameters of a label.
    pub fn free_variables<F>(&self, label_parameters: &F) -> BTreeSet<Variable>
    where
        F: Fn(&Label) -> Vec<Variable>,
    {
        match self {
            Statement::Operation {
                target,
                left,
                right,
                next,
                ..
            } => free_after(next, &[target], &[left, right], label_parameters),
            Statement::Fetch {
                target,
                constant,
                index,
                next,
            } => free_after(next, &[target], &[constant, index], label_parameters),
            Statement::New { target, size, next } => {
                free_after(next, &[target], &[size], label_parameters)
            }
            Statement::Get {
                target,
                reference,
                index,
                next,
            } => free_after(next, &[target], &[reference, index], label_parameters),
            Statement::Set {
                reference,
                index,
                value,
                next,
            } => free_after(next, &[], &[reference, index, value], label_parameters),
            Statement::Delete {
                reference,
                size,
                next,
            } => free_after(next, &[], &[reference, size], label_parameters),
            Statement::Check {
                target,
                reference,
                next,
            } => free_after(next, &[target], &[reference], label_parameters),
            Statement::Let { bindings, next } => {
                let targets: Vec<&Variable> = bindings.iter().map(|(target, _)| target).collect();
                let values: Vec<&Expression> = bindings.iter().map(|(_, value)| value).collect();
                free_after(next, &targets, &values, label_parameters)
            }
            Statement::Jump { target } => label_parameters(target).into_iter().collect(),
            Statement::Switch { scrutinee, targets } => {
                let mut free = variables_of(&[scrutinee]);
                for target in targets {
                    free.extend(label_parameters(target));
                }
                free
            }
            Statement::Invoke { callee, arguments } => {
                let mut free = variables_of(&[callee]);
                free.extend(variables_of(&arguments.iter().collect::<Vec<_>>()));
                free
            }
            Statement::Extern {
                arguments, clauses, ..
            } => {
                let mut free = variables_of(&arguments.iter().collect::<Vec<_>>());
                for clause in clauses {
                    free.extend(
                        label_parameters(&clause.target)
                            .into_iter()
                            .filter(|variable| !clause.parameters.contains(variable)),
                    );
                }
                free
            }
            Statement::Undefined => BTreeSet::new(),
        }
    }
}

/// This function computes the free variables of a binding instruction, i.e., the free variables
/// of the remaining statement without the bound variables, together with the variables used by
/// the instruction.
/// - `next` is the remaining statement.
/// - `bound` are the variables bound by the instruction.
/// - `used` are the operands of the instruction.
/// - `label_parameters` returns the parameters of a label.
fn free_after<F>(
    next: &Statement,
    bound: &[&Variable],
    used: &[&Expression],
    label_parameters: &F,
) -> BTreeSet<Variable>
where
    F: Fn(&Label) -> Vec<Variable>,
{
    let mut free = next.free_variables(label_parameters);
    for variable in bound {
        free.remove(*variable);
    }
    // the operands are evaluated before the targets are bound, so they are added afterwards
    free.extend(variables_of(used));
    free
}

/// This function collects the variables among the given expressions.
/// - `expressions` are the expressions.
fn variables_of(expressions: &[&Expression]) -> BTreeSet<Variable> {
    expressions
        .iter()
        .filter_map(|expression| expression.as_variable())
        .cloned()
        .collect()
}

impl Print for ExternClause {
    /// This implementation prints the clause as `(x, ...) -> l`.
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        comma_separated(&self.parameters, cfg, alloc)
            .parens()
            .append(alloc.space())
            .append(alloc.text("->"))
            .append(alloc.space())
            .append(self.target.print(cfg, alloc))
    }
}

impl Print for Statement {
    /// This implementation prints one instruction per line, so the remaining statement `next`
    /// follows on a new line at the same indentation. Within an instruction the line never breaks,
    /// because line breaks separate instructions in mcode.
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        // the instruction on the current line and the remaining statement, if there is one
        let (line, next): (Builder<'a>, Option<&'a Statement>) = match self {
            Statement::Operation {
                target,
                operator,
                left,
                right,
                next,
            } => (
                bind(
                    target,
                    instruction(operator.keyword(), &[left, right], cfg, alloc),
                    cfg,
                    alloc,
                ),
                Some(next),
            ),
            Statement::Fetch {
                target,
                constant,
                index,
                next,
            } => (
                bind(
                    target,
                    instruction("fetch", &[constant, index], cfg, alloc),
                    cfg,
                    alloc,
                ),
                Some(next),
            ),
            Statement::New { target, size, next } => (
                bind(target, instruction("new", &[size], cfg, alloc), cfg, alloc),
                Some(next),
            ),
            Statement::Get {
                target,
                reference,
                index,
                next,
            } => (
                bind(
                    target,
                    instruction("get", &[reference, index], cfg, alloc),
                    cfg,
                    alloc,
                ),
                Some(next),
            ),
            Statement::Set {
                reference,
                index,
                value,
                next,
            } => (
                instruction("set", &[reference, index, value], cfg, alloc),
                Some(next),
            ),
            Statement::Delete {
                reference,
                size,
                next,
            } => (
                instruction("delete", &[reference, size], cfg, alloc),
                Some(next),
            ),
            Statement::Check {
                target,
                reference,
                next,
            } => (
                bind(
                    target,
                    instruction("check", &[reference], cfg, alloc),
                    cfg,
                    alloc,
                ),
                Some(next),
            ),
            Statement::Let { bindings, next } => {
                let bindings = bindings
                    .iter()
                    .map(|(target, value)| bind(target, value.print(cfg, alloc), cfg, alloc));
                (
                    alloc
                        .keyword("let")
                        .append(alloc.space())
                        .append(comma_separated_docs(bindings, alloc)),
                    Some(next),
                )
            }
            Statement::Jump { target } => (
                alloc
                    .keyword("jump")
                    .append(alloc.space())
                    .append(target.print(cfg, alloc)),
                None,
            ),
            Statement::Switch { scrutinee, targets } => (
                alloc
                    .keyword("switch")
                    .append(alloc.space())
                    .append(scrutinee.print(cfg, alloc))
                    .append(comma_separated(targets, cfg, alloc).parens()),
                None,
            ),
            Statement::Invoke { callee, arguments } => (
                alloc
                    .keyword("invoke")
                    .append(alloc.space())
                    .append(callee.print(cfg, alloc))
                    .append(comma_separated(arguments, cfg, alloc).parens()),
                None,
            ),
            Statement::Extern {
                name,
                arguments,
                clauses,
            } => {
                // the arguments and the clauses share one parenthesized list
                let operands = arguments
                    .iter()
                    .map(|argument| argument.print(cfg, alloc))
                    .chain(clauses.iter().map(|clause| clause.print(cfg, alloc)));
                (
                    alloc
                        .keyword("extern")
                        .append(alloc.space())
                        .append(alloc.text(name.as_str()))
                        .append(comma_separated_docs(operands, alloc).parens()),
                    None,
                )
            }
            Statement::Undefined => (alloc.keyword("undefined"), None),
        };

        match next {
            Some(next) => line.append(alloc.hardline()).append(next.print(cfg, alloc)),
            None => line,
        }
    }
}

/// This function prints a binding instruction `target = rest`.
/// - `target` is the bound variable.
/// - `rest` is the printed right-hand side.
/// - `cfg` is the printer configuration.
/// - `alloc` is the document allocator.
fn bind<'a>(
    target: &'a Variable,
    rest: Builder<'a>,
    cfg: &PrintCfg,
    alloc: &'a Alloc<'a>,
) -> Builder<'a> {
    target
        .print(cfg, alloc)
        .append(alloc.space())
        .append(EQ)
        .append(alloc.space())
        .append(rest)
}

/// This function prints an instruction `keyword e ...` with operands separated by spaces.
/// - `keyword` is the keyword of the instruction.
/// - `operands` are the operands.
/// - `cfg` is the printer configuration.
/// - `alloc` is the document allocator.
fn instruction<'a>(
    keyword: &str,
    operands: &[&'a Expression],
    cfg: &PrintCfg,
    alloc: &'a Alloc<'a>,
) -> Builder<'a> {
    operands
        .iter()
        .fold(alloc.keyword(keyword), |doc, &operand| {
            doc.append(alloc.space()).append(operand.print(cfg, alloc))
        })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::syntax::Value;

    /// This function builds a variable.
    fn var(name: &str) -> Variable {
        Variable(name.to_string())
    }

    /// This test computes the free variables of
    /// ```text
    /// x = add a 1
    /// let y = x, z = y
    /// extern input(y, (w) -> more, () -> done)
    /// ```
    /// where `more` has the parameters `w, z, c` and `done` has the parameter `z`. The `x` bound
    /// by `add` is not free, but the `y` on the right-hand side of the simultaneous `let` refers
    /// to the outer `y`. The clause `(w) -> more` binds `w`, and `z` is bound by the `let`, so
    /// only `c` of the label parameters remains.
    #[test]
    fn free_variables_of_bindings_and_clauses() {
        let statement = Statement::Operation {
            target: var("x"),
            operator: Operator::Add,
            left: var("a").into(),
            right: Value::Word(1).into(),
            next: Box::new(Statement::Let {
                bindings: vec![(var("y"), var("x").into()), (var("z"), var("y").into())],
                next: Box::new(Statement::Extern {
                    name: "input".to_string(),
                    arguments: vec![var("y").into()],
                    clauses: vec![
                        ExternClause {
                            parameters: vec![var("w")],
                            target: Label("more".to_string()),
                        },
                        ExternClause {
                            parameters: vec![],
                            target: Label("done".to_string()),
                        },
                    ],
                }),
            }),
        };
        let label_parameters = |label: &Label| match label.0.as_str() {
            "more" => vec![var("w"), var("z"), var("c")],
            _ => vec![var("z")],
        };

        let expected: BTreeSet<Variable> = [var("a"), var("y"), var("c")].into();
        assert_eq!(statement.free_variables(&label_parameters), expected);
    }
}

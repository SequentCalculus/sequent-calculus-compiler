//! This module defines the declarations and programs of mcode.

use printer::tokens::EQ;
use printer::{Alloc, Builder, DocAllocator, Print, PrintCfg, theme::ThemeExt};

use super::expressions::Value;
use super::names::{ConstantName, FunctionName, Label, Variable};
use super::printing::comma_separated;
use super::statements::Statement;

/// This struct defines a label declaration `def label[parameters] = body`. For the first label of
/// a program, the parameters are bound positionally to the arguments of the host. For every other
/// label, they only annotate the free variables of the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Def {
    /// The name of the label
    pub label: Label,
    /// The parameters of the first label, or the free-variable annotation of any other label
    pub parameters: Vec<Variable>,
    /// The statement executed when jumping to the label
    pub body: Statement,
}

/// This struct defines a function declaration `fun name(parameters) = target`. Invoking the
/// function binds the arguments positionally to the parameters, discards all other variables, and
/// continues at the target label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fun {
    /// The name of the function
    pub name: FunctionName,
    /// The parameters to which the arguments are bound
    pub parameters: Vec<Variable>,
    /// The label at which execution continues
    pub target: Label,
}

/// This struct defines a constant block `val name = values`, which can be read with `fetch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Val {
    /// The name of the constant block
    pub name: ConstantName,
    /// The contents of the constant block
    pub values: Vec<Value>,
}

/// This struct defines programs in mcode. They consist of a list of labels, a list of functions,
/// and a list of constant blocks. Execution begins at the first label, so the order of the labels
/// matters, while the order of functions and constant blocks does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// The labels, starting with the entry point
    pub defs: Vec<Def>,
    /// The functions
    pub funs: Vec<Fun>,
    /// The constant blocks
    pub vals: Vec<Val>,
}

impl Print for Def {
    /// This implementation prints the head `def label[parameters] =` on one line and the body
    /// indented below it.
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        alloc
            .keyword("def")
            .append(alloc.space())
            .append(self.label.print(cfg, alloc))
            .append(comma_separated(&self.parameters, cfg, alloc).brackets())
            .append(alloc.space())
            .append(EQ)
            .append(
                alloc
                    .hardline()
                    .append(self.body.print(cfg, alloc))
                    .nest(cfg.indent),
            )
    }
}

impl Print for Fun {
    /// This implementation prints the function as `fun name(parameters) = target`.
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        alloc
            .keyword("fun")
            .append(alloc.space())
            .append(self.name.print(cfg, alloc))
            .append(comma_separated(&self.parameters, cfg, alloc).parens())
            .append(alloc.space())
            .append(EQ)
            .append(alloc.space())
            .append(self.target.print(cfg, alloc))
    }
}

impl Print for Val {
    /// This implementation prints the constant block as `val name = v, ...`.
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        alloc
            .keyword("val")
            .append(alloc.space())
            .append(self.name.print(cfg, alloc))
            .append(alloc.space())
            .append(EQ)
            .append(alloc.space())
            .append(comma_separated(&self.values, cfg, alloc))
    }
}

impl Print for Program {
    /// This implementation prints the labels first, starting with the entry point, followed by
    /// the functions and the constant blocks. The output ends with a line break.
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        // We usually separate declarations with an empty line, except when the `omit_decl_sep`
        // option is set.
        let separator = if cfg.omit_decl_sep {
            alloc.hardline()
        } else {
            alloc.hardline().append(alloc.hardline())
        };
        let declarations = self
            .defs
            .iter()
            .map(|def| def.print(cfg, alloc))
            .chain(self.funs.iter().map(|fun| fun.print(cfg, alloc)))
            .chain(self.vals.iter().map(|val| val.print(cfg, alloc)));
        alloc
            .intersperse(declarations, separator)
            .append(alloc.hardline())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::{Expression, ExternClause};
    use printer::{Print, PrintCfg};

    /// This function builds a variable.
    fn var(name: &str) -> Variable {
        Variable(name.to_string())
    }

    /// This function builds a label.
    fn label(name: &str) -> Label {
        Label(name.to_string())
    }

    /// This function builds a variable expression.
    fn var_exp(name: &str) -> Expression {
        var(name).into()
    }

    /// This test checks the layout of a whole program: labels first, then functions, then
    /// constant blocks, separated by empty lines, with empty parameter lists, indented bodies, and
    /// a final line break.
    #[test]
    fn program_layout() {
        let program = Program {
            defs: vec![
                Def {
                    label: label("main"),
                    parameters: vec![var("n")],
                    body: Statement::Fetch {
                        target: var("f"),
                        constant: Value::Constant(ConstantName("table".to_string())).into(),
                        index: Value::Word(0).into(),
                        next: Box::new(Statement::Invoke {
                            callee: var_exp("f"),
                            arguments: vec![var_exp("n")],
                        }),
                    },
                },
                Def {
                    label: label("done"),
                    parameters: vec![],
                    body: Statement::Undefined,
                },
            ],
            funs: vec![Fun {
                name: FunctionName("stop".to_string()),
                parameters: vec![var("x")],
                target: label("done"),
            }],
            vals: vec![Val {
                name: ConstantName("table".to_string()),
                values: vec![Value::Function(FunctionName("stop".to_string()))],
            }],
        };

        let expected = "\
def main[n] =
    f = fetch table 0
    invoke f(n)

def done[] =
    undefined

fun stop(x) = done

val table = stop
";
        assert_eq!(program.print_to_string(None), expected);
    }

    /// This test checks that an instruction never breaks across lines, even if it is far wider
    /// than the configured width, because mcode separates instructions by line breaks. It also
    /// covers the shared argument list of `extern` with several clauses and the `let` with several
    /// bindings.
    #[test]
    fn instruction_stays_on_one_line() {
        let statement = Statement::Let {
            bindings: vec![(var("a"), var_exp("b")), (var("b"), var_exp("a"))],
            next: Box::new(Statement::Extern {
                name: "input".to_string(),
                arguments: vec![var_exp("a"), Value::Word(u64::MAX).into()],
                clauses: vec![
                    ExternClause {
                        parameters: vec![],
                        target: label("eof"),
                    },
                    ExternClause {
                        parameters: vec![var("x"), var("y")],
                        target: label("more"),
                    },
                ],
            }),
        };
        let narrow = PrintCfg {
            width: 5,
            ..PrintCfg::default()
        };

        let expected = "\
let a = b, b = a
extern input(a, 18446744073709551615, () -> eof, (x, y) -> more)";
        assert_eq!(statement.print_to_string(Some(&narrow)), expected);
    }
}

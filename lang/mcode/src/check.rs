//! This module checks that an mcode program is well-formed. The checks mirror those of the parser
//! of the Idris specification in the machine-code repository, so a program that passes them is
//! accepted there. A few checks go further and reject programs which the parser accepts but which
//! are certainly not intended, like duplicate parameters.

use std::collections::HashSet;

use thiserror::Error;

use crate::syntax::names::is_valid_name;
use crate::syntax::{Expression, Label, Program, Statement, Value, Variable};

/// This enum defines the reasons why a program is not well-formed.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    #[error("The program has no label, so there is no entry point")]
    NoEntryLabel,
    #[error("`{0}` is not a valid name")]
    InvalidName(String),
    #[error("`{0}` is declared twice")]
    DuplicateDeclaration(String),
    #[error("The label `{0}` is not declared")]
    UndefinedLabel(String),
    #[error("The function `{0}` is not declared")]
    UndefinedFunction(String),
    #[error("The constant block `{0}` is not declared")]
    UndefinedConstant(String),
    #[error("The variable `{0}` has the name of a function or constant block")]
    VariableNamedLikeDeclaration(String),
    #[error("The variable `{0}` is bound twice by the same parameter list or `let`")]
    DuplicateVariable(String),
    #[error("A `switch` has no target labels")]
    EmptySwitch,
    #[error("The constant block `{0}` is empty")]
    EmptyConstant(String),
}

impl Program {
    /// This function checks that the program is well-formed:
    /// - There is at least one label, the first one is the entry point.
    /// - All names are valid identifiers and no keywords.
    /// - Labels are unique among labels, functions and constant blocks are unique among functions
    ///   and constant blocks, and no constant block has the name of a label. A function may have
    ///   the name of a label.
    /// - All labels, functions, and constant blocks that are referenced are declared.
    /// - No variable has the name of a function or constant block. The parser would resolve such
    ///   a name to the declaration instead of the variable.
    /// - Parameter lists and the targets of a `let` are free of duplicates.
    /// - Every `switch` has a target and every constant block a value.
    pub fn check(&self) -> Result<(), CheckError> {
        if self.defs.is_empty() {
            return Err(CheckError::NoEntryLabel);
        }

        let mut labels = HashSet::new();
        for def in &self.defs {
            declare(&mut labels, &def.label.0)?;
        }
        // functions and constant blocks share the name resolution in expressions
        let mut functions = HashSet::new();
        let mut constants = HashSet::new();
        for fun in &self.funs {
            declare(&mut functions, &fun.name.0)?;
        }
        for val in &self.vals {
            if functions.contains(val.name.0.as_str()) || labels.contains(val.name.0.as_str()) {
                return Err(CheckError::DuplicateDeclaration(val.name.0.clone()));
            }
            declare(&mut constants, &val.name.0)?;
        }

        let declarations = Declarations {
            labels,
            functions,
            constants,
        };
        for def in &self.defs {
            declarations.check_parameters(&def.parameters)?;
            declarations.check_statement(&def.body)?;
        }
        for fun in &self.funs {
            declarations.check_parameters(&fun.parameters)?;
            declarations.check_label(&fun.target)?;
        }
        for val in &self.vals {
            if val.values.is_empty() {
                return Err(CheckError::EmptyConstant(val.name.0.clone()));
            }
            for value in &val.values {
                declarations.check_value(value)?;
            }
        }
        Ok(())
    }
}

/// This function adds a valid name to a set of declared names.
/// - `declared` is the set of declared names.
/// - `name` is the new name.
fn declare<'a>(declared: &mut HashSet<&'a str>, name: &'a str) -> Result<(), CheckError> {
    check_name(name)?;
    if declared.insert(name) {
        Ok(())
    } else {
        Err(CheckError::DuplicateDeclaration(name.to_string()))
    }
}

/// This function checks that a name is a valid identifier and no keyword.
/// - `name` is the name to check.
fn check_name(name: &str) -> Result<(), CheckError> {
    if is_valid_name(name) {
        Ok(())
    } else {
        Err(CheckError::InvalidName(name.to_string()))
    }
}

/// This struct contains the names declared in a program, against which the references in the
/// bodies are checked.
struct Declarations<'a> {
    labels: HashSet<&'a str>,
    functions: HashSet<&'a str>,
    constants: HashSet<&'a str>,
}

impl Declarations<'_> {
    /// This function checks the instructions of a statement one after another.
    /// - `statement` is the statement to check.
    fn check_statement(&self, statement: &Statement) -> Result<(), CheckError> {
        // walk along the sequence of instructions instead of recursing into `next`
        let mut current = statement;
        loop {
            current = match current {
                Statement::Operation {
                    target,
                    left,
                    right,
                    next,
                    ..
                } => {
                    self.check_expressions(&[left, right])?;
                    self.check_variable(target)?;
                    next
                }
                Statement::Fetch {
                    target,
                    constant,
                    index,
                    next,
                } => {
                    self.check_expressions(&[constant, index])?;
                    self.check_variable(target)?;
                    next
                }
                Statement::New { target, size, next } => {
                    self.check_expressions(&[size])?;
                    self.check_variable(target)?;
                    next
                }
                Statement::Get {
                    target,
                    reference,
                    index,
                    next,
                } => {
                    self.check_expressions(&[reference, index])?;
                    self.check_variable(target)?;
                    next
                }
                Statement::Set {
                    reference,
                    index,
                    value,
                    next,
                } => {
                    self.check_expressions(&[reference, index, value])?;
                    next
                }
                Statement::Delete {
                    reference,
                    size,
                    next,
                } => {
                    self.check_expressions(&[reference, size])?;
                    next
                }
                Statement::Check {
                    target,
                    reference,
                    next,
                } => {
                    self.check_expressions(&[reference])?;
                    self.check_variable(target)?;
                    next
                }
                Statement::Let { bindings, next } => {
                    for (_, value) in bindings {
                        self.check_expression(value)?;
                    }
                    let targets: Vec<Variable> =
                        bindings.iter().map(|(target, _)| target.clone()).collect();
                    self.check_parameters(&targets)?;
                    next
                }
                Statement::Jump { target } => return self.check_label(target),
                Statement::Switch { scrutinee, targets } => {
                    self.check_expression(scrutinee)?;
                    if targets.is_empty() {
                        return Err(CheckError::EmptySwitch);
                    }
                    for target in targets {
                        self.check_label(target)?;
                    }
                    return Ok(());
                }
                Statement::Invoke { callee, arguments } => {
                    self.check_expression(callee)?;
                    for argument in arguments {
                        self.check_expression(argument)?;
                    }
                    return Ok(());
                }
                Statement::Extern {
                    name,
                    arguments,
                    clauses,
                } => {
                    check_name(name)?;
                    for argument in arguments {
                        self.check_expression(argument)?;
                    }
                    for clause in clauses {
                        self.check_parameters(&clause.parameters)?;
                        self.check_label(&clause.target)?;
                    }
                    return Ok(());
                }
                Statement::Undefined => return Ok(()),
            };
        }
    }

    /// This function checks that a list of variables bound together is free of duplicates.
    /// - `parameters` are the bound variables.
    fn check_parameters(&self, parameters: &[Variable]) -> Result<(), CheckError> {
        let mut seen = HashSet::new();
        for parameter in parameters {
            self.check_variable(parameter)?;
            if !seen.insert(parameter) {
                return Err(CheckError::DuplicateVariable(parameter.0.clone()));
            }
        }
        Ok(())
    }

    /// This function checks that a variable has a valid name which is not the name of a function
    /// or constant block.
    /// - `variable` is the variable to check.
    fn check_variable(&self, variable: &Variable) -> Result<(), CheckError> {
        check_name(&variable.0)?;
        let name = variable.0.as_str();
        if self.functions.contains(name) || self.constants.contains(name) {
            Err(CheckError::VariableNamedLikeDeclaration(name.to_string()))
        } else {
            Ok(())
        }
    }

    /// This function checks a list of operands.
    /// - `expressions` are the operands.
    fn check_expressions(&self, expressions: &[&Expression]) -> Result<(), CheckError> {
        for expression in expressions {
            self.check_expression(expression)?;
        }
        Ok(())
    }

    /// This function checks an operand.
    /// - `expression` is the operand.
    fn check_expression(&self, expression: &Expression) -> Result<(), CheckError> {
        match expression {
            Expression::Variable(variable) => self.check_variable(variable),
            Expression::Value(value) => self.check_value(value),
        }
    }

    /// This function checks that a function or constant block in a value is declared.
    /// - `value` is the value to check.
    fn check_value(&self, value: &Value) -> Result<(), CheckError> {
        match value {
            Value::Function(name) if !self.functions.contains(name.0.as_str()) => {
                Err(CheckError::UndefinedFunction(name.0.clone()))
            }
            Value::Constant(name) if !self.constants.contains(name.0.as_str()) => {
                Err(CheckError::UndefinedConstant(name.0.clone()))
            }
            _ => Ok(()),
        }
    }

    /// This function checks that a label is declared.
    /// - `label` is the label to check.
    fn check_label(&self, label: &Label) -> Result<(), CheckError> {
        if self.labels.contains(label.0.as_str()) {
            Ok(())
        } else {
            Err(CheckError::UndefinedLabel(label.0.clone()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CheckError;
    use crate::syntax::*;

    /// This function builds the well-formed program
    /// ```text
    /// def main[n] =
    ///     jump loop
    ///
    /// def loop[n] =
    ///     extern exit(n)
    ///
    /// fun loop(n) = loop
    ///
    /// val table = loop
    /// ```
    /// in which a label and a function share a name.
    fn program() -> Program {
        let n = Variable("n".to_string());
        Program {
            defs: vec![
                Def {
                    label: Label("main".to_string()),
                    parameters: vec![n.clone()],
                    body: Statement::Jump {
                        target: Label("loop".to_string()),
                    },
                },
                Def {
                    label: Label("loop".to_string()),
                    parameters: vec![n.clone()],
                    body: Statement::Extern {
                        name: "exit".to_string(),
                        arguments: vec![n.clone().into()],
                        clauses: vec![],
                    },
                },
            ],
            funs: vec![Fun {
                name: FunctionName("loop".to_string()),
                parameters: vec![n],
                target: Label("loop".to_string()),
            }],
            vals: vec![Val {
                name: ConstantName("table".to_string()),
                values: vec![Value::Function(FunctionName("loop".to_string()))],
            }],
        }
    }

    /// This type defines a change that breaks one check in the program above.
    type Breakage = fn(&mut Program);

    /// This test checks that the program above is accepted.
    #[test]
    fn accepts_well_formed_program() {
        assert_eq!(program().check(), Ok(()));
    }

    /// This test checks that typical violations are rejected with the right error. Each case
    /// breaks the well-formed program above in one place.
    #[test]
    fn rejects_ill_formed_programs() {
        let cases: Vec<(Breakage, CheckError)> = vec![
            (
                |program| program.defs[0].parameters = vec![Variable("let".to_string())],
                CheckError::InvalidName("let".to_string()),
            ),
            (
                |program| program.vals[0].name = ConstantName("main".to_string()),
                CheckError::DuplicateDeclaration("main".to_string()),
            ),
            (
                |program| program.defs[0].parameters = vec![Variable("table".to_string())],
                CheckError::VariableNamedLikeDeclaration("table".to_string()),
            ),
            (
                |program| {
                    program.defs[0].body = Statement::Let {
                        bindings: vec![
                            (Variable("x".to_string()), Value::Word(1).into()),
                            (Variable("x".to_string()), Value::Word(2).into()),
                        ],
                        next: Box::new(Statement::Undefined),
                    }
                },
                CheckError::DuplicateVariable("x".to_string()),
            ),
            (
                |program| {
                    program.defs[0].body = Statement::Switch {
                        scrutinee: Expression::Variable(Variable("n".to_string())),
                        targets: vec![],
                    }
                },
                CheckError::EmptySwitch,
            ),
            (
                |program| program.funs[0].target = Label("nowhere".to_string()),
                CheckError::UndefinedLabel("nowhere".to_string()),
            ),
        ];

        for (break_program, expected) in cases {
            let mut program = program();
            break_program(&mut program);
            assert_eq!(program.check(), Err(expected));
        }
    }
}

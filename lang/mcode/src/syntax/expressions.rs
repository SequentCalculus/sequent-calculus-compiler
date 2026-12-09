//! This module defines the values, expressions, and operators of mcode.

use printer::{Alloc, Builder, DocAllocator, Print, PrintCfg, theme::ThemeExt};

use super::names::{ConstantName, FunctionName, Variable};

/// This enum defines the values that can be written in mcode programs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A 64-bit word, written in decimal. For now only positive numbers are allowed.
    Word(u64),
    /// The name of a function, which can be called with `invoke`.
    Function(FunctionName),
    /// The name of a constant block, which can be read with `fetch`.
    Constant(ConstantName),
    /// The null reference, which `check` distinguishes from references to heap blocks.
    Null,
    /// The undefined value. Passing it around is allowed, observing it is undefined behavior.
    Undefined,
}

/// This enum defines the expressions of mcode, which are the operands of all statements. An
/// expression is either a variable or a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expression {
    /// A variable, which evaluates to the value it currently holds.
    Variable(Variable),
    /// A value, which evaluates to itself.
    Value(Value),
}

impl Expression {
    /// This function returns the variable of the expression, if it is one.
    pub fn as_variable(&self) -> Option<&Variable> {
        match self {
            Expression::Variable(variable) => Some(variable),
            Expression::Value(_) => None,
        }
    }
}

impl From<Variable> for Expression {
    fn from(variable: Variable) -> Expression {
        Expression::Variable(variable)
    }
}

impl From<Value> for Expression {
    fn from(value: Value) -> Expression {
        Expression::Value(value)
    }
}

/// This enum defines the binary operators of mcode. All operators take two words and return a
/// word. Some read the words as unsigned integers, others as two's complement integers. The
/// comparison operators return 1 if the comparison holds and 0 otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operator {
    /// Addition modulo 2^64, written `add`.
    Add,
    /// Subtraction modulo 2^64, written `sub`.
    Sub,
    /// Multiplication modulo 2^64, written `mul`.
    Mul,
    /// Unsigned division, written `div`. Division by zero is undefined behavior.
    Div,
    /// Unsigned remainder, written `mod`. Division by zero is undefined behavior.
    Mod,
    /// Signed division rounded toward zero, written `sdiv`. Division by zero and the minimum
    /// divided by -1 are undefined behavior.
    Sdiv,
    /// Remainder of signed division with the sign of the dividend, written `srem`. Undefined in
    /// the same cases as `sdiv`.
    Srem,
    /// Bitwise and, written `and`.
    And,
    /// Bitwise inclusive or, written `or`.
    Or,
    /// Bitwise exclusive or, written `xor`.
    Xor,
    /// Equality, written `equ`.
    Equ,
    /// Unsigned less-than, written `sma`.
    Sma,
    /// Unsigned greater-than, written `gre`.
    Gre,
    /// Signed less-than, written `slt`.
    Slt,
    /// Signed greater-than, written `sgt`.
    Sgt,
}

impl Operator {
    /// This function returns the keyword with which the operator is written.
    pub fn keyword(self) -> &'static str {
        match self {
            Operator::Add => "add",
            Operator::Sub => "sub",
            Operator::Mul => "mul",
            Operator::Div => "div",
            Operator::Mod => "mod",
            Operator::Sdiv => "sdiv",
            Operator::Srem => "srem",
            Operator::And => "and",
            Operator::Or => "or",
            Operator::Xor => "xor",
            Operator::Equ => "equ",
            Operator::Sma => "sma",
            Operator::Gre => "gre",
            Operator::Slt => "slt",
            Operator::Sgt => "sgt",
        }
    }
}

impl Print for Value {
    /// This implementation prints words in decimal and all other values by their name or keyword.
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        match self {
            Value::Word(word) => alloc.text(word.to_string()),
            Value::Function(name) => name.print(cfg, alloc),
            Value::Constant(name) => name.print(cfg, alloc),
            Value::Null => alloc.keyword("null"),
            Value::Undefined => alloc.keyword("undefined"),
        }
    }
}

impl Print for Expression {
    /// This implementation prints the variable or value of the expression.
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        match self {
            Expression::Variable(variable) => variable.print(cfg, alloc),
            Expression::Value(value) => value.print(cfg, alloc),
        }
    }
}

impl Print for Operator {
    /// This implementation prints the keyword of the operator.
    fn print<'a>(&'a self, _cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        alloc.keyword(self.keyword())
    }
}

//! This module contains the translation of the [`Op`] statement.

use axcut::syntax::BinOp;
use axcut::syntax::statements::Op;
use mcode::syntax::{Operator, Statement};

use crate::renaming::Renaming;
use crate::translating::{Translating, TranslatingState};

impl Translating for Op {
    type Target = Statement;

    /// This implementation binds a fresh variable to the result with `z = o x y`. The operands
    /// stay in the context. Division and remainder are unsigned in mcode, so they differ from
    /// AxCut for negative operands.
    fn translate(&self, mut rho: Renaming, state: &mut TranslatingState) -> Self::Target {
        let left = rho.lookup(&self.fst).clone().into();
        let right = rho.lookup(&self.snd).clone().into();
        let target = state.names.fresh_variable(&self.var.name);
        rho.push(self.var.clone(), target.clone());
        Statement::Operation {
            target,
            operator: operator(&self.op),
            left,
            right,
            next: Box::new(self.next.translate(rho, state)),
        }
    }
}

/// This function returns the mcode operator for an arithmetic operator of AxCut.
/// - `op` is the operator of AxCut.
fn operator(op: &BinOp) -> Operator {
    match op {
        BinOp::Sum => Operator::Add,
        BinOp::Sub => Operator::Sub,
        BinOp::Prod => Operator::Mul,
        BinOp::Div => Operator::Div,
        BinOp::Rem => Operator::Mod,
    }
}

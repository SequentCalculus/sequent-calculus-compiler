//! This module contains the translation of each [AxCut](axcut) statement into [mcode](mcode). Each
//! form has its own module implementing [`Translating`] for it.

pub mod call;
pub mod exit;
pub mod ifc;
pub mod r#let;
pub mod literal;
pub mod op;
pub mod print;
pub mod substitute;
pub mod switch;

use axcut::syntax::Statement;

use crate::renaming::Renaming;
use crate::translating::{Translating, TranslatingState};

impl Translating for Statement {
    type Target = mcode::syntax::Statement;

    fn translate(&self, rho: Renaming, state: &mut TranslatingState) -> Self::Target {
        match self {
            Statement::Substitute(substitute) => substitute.translate(rho, state),
            Statement::Literal(literal) => literal.translate(rho, state),
            Statement::Exit(exit) => exit.translate(rho, state),
            Statement::Op(op) => op.translate(rho, state),
            Statement::Call(call) => call.translate(rho, state),
            Statement::PrintI64(print) => print.translate(rho, state),
            Statement::IfC(ifc) => ifc.translate(rho, state),
            Statement::Let(r#let) => r#let.translate(rho, state),
            Statement::Switch(switch) => switch.translate(rho, state),
            Statement::Create(_) | Statement::Invoke(_) => todo!("step 8"),
            Statement::Unreachable(_) => todo!("step 9"),
        }
    }
}

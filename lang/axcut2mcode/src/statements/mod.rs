//! This module contains the translation of each [AxCut](axcut) statement into [mcode](mcode). Each
//! form has its own module implementing [`Translating`] for it.

pub mod call;
pub mod create;
pub mod exit;
pub mod ifc;
pub mod invoke;
pub mod r#let;
pub mod literal;
pub mod op;
pub mod print;
pub mod substitute;
pub mod switch;
pub mod unreachable;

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
            Statement::Create(create) => create.translate(rho, state),
            Statement::Invoke(invoke) => invoke.translate(rho, state),
            Statement::Unreachable(unreachable) => unreachable.translate(rho, state),
        }
    }
}

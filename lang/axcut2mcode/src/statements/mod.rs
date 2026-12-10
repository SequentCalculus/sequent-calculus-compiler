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

use crate::context::Context;
use crate::translating::{Translating, TranslatingState};

impl Translating for Statement {
    type Target = mcode::syntax::Statement;

    fn translate(&self, context: Context, state: &mut TranslatingState) -> Self::Target {
        match self {
            Statement::Substitute(substitute) => substitute.translate(context, state),
            Statement::Literal(literal) => literal.translate(context, state),
            Statement::Exit(exit) => exit.translate(context, state),
            Statement::Op(op) => op.translate(context, state),
            Statement::Call(call) => call.translate(context, state),
            Statement::PrintI64(print) => print.translate(context, state),
            Statement::IfC(ifc) => ifc.translate(context, state),
            Statement::Let(r#let) => r#let.translate(context, state),
            Statement::Switch(switch) => switch.translate(context, state),
            Statement::Create(create) => create.translate(context, state),
            Statement::Invoke(invoke) => invoke.translate(context, state),
            Statement::Unreachable(unreachable) => unreachable.translate(context, state),
        }
    }
}

use std::collections::HashMap;
use std::rc::Rc;

use axcut::{
    syntax::{Def, ID, Identifier, Statement, statements::Clause},
    traits::substitution::Subst,
};
pub trait InlineUsedOnce {
    fn inline_used_once(self, to_inline: &mut HashMap<Identifier, Def>) -> Self;
}

impl InlineUsedOnce for Statement {
    fn inline_used_once(self, to_inline: &mut HashMap<Identifier, Def>) -> Statement {
        match self {
            Statement::Call(call) => match to_inline.remove(&call.label) {
                Some(def) => {
                    let params: Vec<ID> = def.context.iter_ids().collect();
                    let args: Vec<Identifier> = call.args.into_iter_vars().collect();
                    let subst: Vec<(ID, Identifier)> = params.into_iter().zip(args).collect();
                    let body = def.body.subst_sim(&subst);
                    body.inline_used_once(to_inline)
                }
                None => call.into(),
            },
            Statement::Literal(mut lit) => {
                lit.next = lit.next.inline_used_once(to_inline);
                lit.into()
            }
            Statement::Let(mut l) => {
                l.next = l.next.inline_used_once(to_inline);
                l.into()
            }
            Statement::Op(mut op) => {
                op.next = op.next.inline_used_once(to_inline);
                op.into()
            }
            Statement::PrintI64(mut print) => {
                print.next = print.next.inline_used_once(to_inline);
                print.into()
            }
            Statement::Substitute(mut subst) => {
                subst.next = subst.next.inline_used_once(to_inline);
                subst.into()
            }
            Statement::IfC(mut ifc) => {
                ifc.thenc = ifc.thenc.inline_used_once(to_inline);
                ifc.elsec = ifc.elsec.inline_used_once(to_inline);
                ifc.into()
            }
            Statement::Switch(mut switch) => {
                switch.clauses = switch.clauses.inline_used_once(to_inline);
                switch.into()
            }
            Statement::Create(mut create) => {
                create.clauses = create.clauses.inline_used_once(to_inline);
                create.next = create.next.inline_used_once(to_inline);
                create.into()
            }
            Statement::Exit(_) | Statement::Invoke(_) | Statement::Unreachable(_) => self,
        }
    }
}

impl InlineUsedOnce for Rc<Statement> {
    fn inline_used_once(self, to_inline: &mut HashMap<Identifier, Def>) -> Self {
        Rc::new(Rc::unwrap_or_clone(self).inline_used_once(to_inline))
    }
}

impl InlineUsedOnce for Vec<Clause> {
    fn inline_used_once(self, to_inline: &mut HashMap<Identifier, Def>) -> Self {
        self.into_iter()
            .map(|mut cl| {
                cl.body = cl.body.inline_used_once(to_inline);
                cl
            })
            .collect()
    }
}

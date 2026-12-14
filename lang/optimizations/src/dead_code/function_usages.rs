use std::collections::HashMap;

use axcut::syntax::{Def, Identifier, Statement};

use super::Usage;

pub trait FunctionUsages {
    fn function_usages(
        &self,
        defs: &[Def],
        indices: &HashMap<Identifier, usize>,
        used_labels: &mut HashMap<Identifier, Usage>,
    );
}

impl FunctionUsages for Statement {
    fn function_usages(
        &self,
        defs: &[Def],
        indices: &HashMap<Identifier, usize>,
        used_labels: &mut HashMap<Identifier, Usage>,
    ) {
        match self {
            Statement::Call(call) => {
                let callee = &call.label;
                match used_labels.get(callee) {
                    None => {
                        used_labels.insert(callee.clone(), Usage::Once);
                        let index = indices[callee];
                        let def = &defs[index];
                        def.body.function_usages(defs, indices, used_labels);
                    }
                    Some(Usage::Once) => {
                        used_labels.insert(callee.clone(), Usage::Multiple);
                    }
                    Some(Usage::Multiple) => {}
                }
            }
            Statement::Substitute(subst) => subst.next.function_usages(defs, indices, used_labels),
            Statement::Let(l) => l.next.function_usages(defs, indices, used_labels),
            Statement::Switch(switch) => {
                for clause in switch.clauses.iter() {
                    clause.body.function_usages(defs, indices, used_labels);
                }
            }
            Statement::Create(create) => {
                for clause in create.clauses.iter() {
                    clause.body.function_usages(defs, indices, used_labels);
                }
                create.next.function_usages(defs, indices, used_labels);
            }
            Statement::Literal(lit) => lit.next.function_usages(defs, indices, used_labels),
            Statement::Op(op) => op.next.function_usages(defs, indices, used_labels),
            Statement::PrintI64(print) => print.next.function_usages(defs, indices, used_labels),
            Statement::IfC(ifc) => {
                ifc.thenc.function_usages(defs, indices, used_labels);
                ifc.elsec.function_usages(defs, indices, used_labels);
            }
            Statement::Invoke(_) | Statement::Exit(_) | Statement::Unreachable(_) => {}
        }
    }
}

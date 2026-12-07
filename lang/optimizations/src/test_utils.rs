//! Utilities for unit tests of the optimization passes.

use std::{collections::HashMap, rc::Rc};

use axcut::syntax::{Def, ID, Identifier, Statement, names::fresh_identifier};

use crate::inline::uniquify_bound_vars::UniquifyBoundVars;

/// Asserts that two lists of definitions are equal up to renaming of variable ids and label ids.
/// Names of variables and labels still have to coincide, only their ids may differ.
#[track_caller]
pub fn assert_alpha_eq(actual: &[Def], expected: &[Def]) {
    assert_eq!(alpha_normalize(actual), alpha_normalize(expected));
}

/// Renames all variables of each definition to canonical ids (in order of binding), and all
/// labels to canonical ids (in order of first occurrence in the whole list of definitions).
pub fn alpha_normalize(defs: &[Def]) -> Vec<Def> {
    let mut labels: HashMap<Identifier, ID> = HashMap::new();
    let mut normalize_label = |label: &mut Identifier| {
        let next = labels.len() + 1;
        label.id = *labels.entry(label.clone()).or_insert(next);
    };

    defs.iter()
        .cloned()
        .map(|mut def| {
            let mut max_id = 0;
            let mut renaming = HashMap::new();
            for var in def.context.iter_vars_mut() {
                let fresh = fresh_identifier(&mut max_id, &var.name);
                renaming.insert(var.id, fresh.clone());
                *var = fresh;
            }
            def.body = def.body.uniquify_bound_vars(&mut renaming, &mut max_id);

            normalize_label(&mut def.name);
            normalize_label_calls(&mut def.body, &mut normalize_label);
            def
        })
        .collect()
}

fn normalize_label_calls(stmt: &mut Statement, f: &mut impl FnMut(&mut Identifier)) {
    let mut go = |stmt: &mut Rc<Statement>| normalize_label_calls(Rc::make_mut(stmt), f);
    match stmt {
        Statement::Call(call) => f(&mut call.label),
        Statement::Substitute(subst) => go(&mut subst.next),
        Statement::Let(l) => go(&mut l.next),
        Statement::Literal(lit) => go(&mut lit.next),
        Statement::Op(op) => go(&mut op.next),
        Statement::PrintI64(print) => go(&mut print.next),
        Statement::IfC(ifc) => {
            go(&mut ifc.thenc);
            go(&mut ifc.elsec);
        }
        Statement::Switch(switch) => switch.clauses.iter_mut().for_each(|c| go(&mut c.body)),
        Statement::Create(create) => {
            create.clauses.iter_mut().for_each(|c| go(&mut c.body));
            go(&mut create.next);
        }
        Statement::Invoke(_) | Statement::Exit(_) | Statement::Unreachable(_) => {}
    }
}

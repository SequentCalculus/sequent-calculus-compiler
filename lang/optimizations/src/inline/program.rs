use axcut::{
    syntax::{Def, ID, Identifier, Prog, Statement},
    traits::substitution::Subst,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
};

use super::{
    Budget,
    length::{DefWithLen, Length},
    uniquify_bound_vars::UniquifyBoundVars,
};

pub fn inline(prog: &mut Prog) {
    //TODO: inline all exactly used once defs first
    prog.use_defs_and_max_id(|defs, mut max_id| {
        let mut def_map: HashMap<Identifier, DefWithLen> = HashMap::with_capacity(defs.len());
        for (i, def) in defs.iter().enumerate() {
            let len = def.body.len();
            def_map.insert(def.name.clone(), DefWithLen { index: i, len});
        }

        let inlined_defs = inline_bfs(&defs, &def_map, &mut max_id, |len| Budget::new(len));
        (inlined_defs, max_id)
    });
}

/// Inlines into definitions up to a certain size limit using BFS
fn inline_bfs<F>(
    defs: &[Def],
    def_map: &HashMap<Identifier, DefWithLen>,
    max_id: &mut usize,
    calc_budget: F
) -> Vec<Def> 
where F: Fn(i32) -> Budget {
    // This makes the pass do way more work
    let mut queue_defs = defs.to_owned();
    let mut queue: VecDeque<(&mut Statement, Budget)> = queue_defs
        .iter_mut()
        .map(|d| (&mut d.body, calc_budget(def_map[&d.name].len)))
        .collect();
    while let Some((stmt, budget)) = queue.pop_front() {
        if budget.get() <= 0 {
            continue;
        }
        match stmt {
            Statement::Call(call) => {
                let mut callee_info;
                let mut callee;
                let mut visited: HashSet<ID> = HashSet::new();
                let mut cycle = false;
                // Special case: A circular chain of calls, which would never decrease the budget
                loop {
                    visited.insert(call.label.id);
                    callee_info = def_map.get(&call.label).unwrap();
                    callee = defs[callee_info.index].clone();
                    let Statement::Call(chain_call) = &callee.body else {
                        break;
                    };
                    if visited.contains(&chain_call.label.id) {
                        cycle = true;
                        break;
                    }
                    let arg_iter = call.args.bindings.iter().map(|a| a.var.clone());
                    let param_id_iter = callee.context.bindings.iter().map(|p| p.var.id);
                    let subst: Vec<(ID, Identifier)> = param_id_iter.zip(arg_iter).collect();
                    *call = chain_call.clone().subst_sim(&subst);
                }

                let growth = callee_info.len - 1;
                if growth <= budget.get() {
                    budget.decr(growth);
                    let arg_iter = call.args.bindings.iter().map(|a| a.var.clone());
                    let param_id_iter = callee.context.bindings.iter().map(|p| p.var.id);
                    let subst: Vec<(ID, Identifier)> = param_id_iter.zip(arg_iter).collect();
                    let mut renaming = HashMap::from_iter(subst);
                    let unique_body = callee.body.uniquify_bound_vars(&mut renaming, max_id);
                    *stmt = unique_body;
                    if !cycle {
                        queue.push_back((stmt, budget));
                    }
                }
            }
            Statement::Create(create) => {
                for clause in create.clauses.iter_mut() {
                    let body: &mut Statement = Rc::make_mut(&mut clause.body);
                    queue.push_back((body, budget.clone()));
                }
                let next: &mut Statement = Rc::make_mut(&mut create.next);
                queue.push_back((next, budget));
            }
            Statement::Switch(switch) => {
                for clause in switch.clauses.iter_mut() {
                    let body: &mut Statement = Rc::make_mut(&mut clause.body);
                    queue.push_back((body, budget.clone()));
                }
            }
            Statement::IfC(ifc) => {
                let thn: &mut Statement = Rc::make_mut(&mut ifc.thenc);
                let els: &mut Statement = Rc::make_mut(&mut ifc.elsec);
                queue.push_back((thn, budget.clone()));
                queue.push_back((els, budget.clone()));
            }
            Statement::Substitute(subst) => {
                let next: &mut Statement = Rc::make_mut(&mut subst.next);
                queue.push_back((next, budget));
            }
            Statement::Let(l) => {
                let next: &mut Statement = Rc::make_mut(&mut l.next);
                queue.push_back((next, budget));
            }
            Statement::Literal(lit) => {
                let next: &mut Statement = Rc::make_mut(&mut lit.next);
                queue.push_back((next, budget));
            }
            Statement::Op(op) => {
                let next: &mut Statement = Rc::make_mut(&mut op.next);
                queue.push_back((next, budget));
            }
            Statement::PrintI64(print) => {
                let next: &mut Statement = Rc::make_mut(&mut print.next);
                queue.push_back((next, budget));
            }
            Statement::Invoke(_) | Statement::Exit(_) | Statement::Unreachable(_) => {}
        }
    }

    queue_defs
}

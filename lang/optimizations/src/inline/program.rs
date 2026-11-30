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
    prog.use_defs_and_max_id(|defs, mut max_id| {
        let mut def_map: HashMap<Identifier, DefWithLen> = HashMap::with_capacity(defs.len());
        def_map.extend(defs.iter().enumerate().map(|(i, def)| {
            let len = def.body.len();
            (def.name.clone(), DefWithLen { index: i, len })
        }));

        let inlined_defs = inline_bfs(&defs, &def_map, &mut max_id);
        (inlined_defs, max_id)
    });
}

/// Inlines into definitions up to a certain size limit using BFS
fn inline_bfs(
    defs: &[Def],
    def_map: &HashMap<Identifier, DefWithLen>,
    max_id: &mut usize,
) -> Vec<Def> {
    // This makes the pass do way more work
    let mut queue_defs = defs.to_owned();
    let size_limit = 1000;
    let mut queue: VecDeque<(&mut Statement, Budget)> = queue_defs
        .iter_mut()
        .map(|d| (&mut d.body, Budget::new(size_limit)))
        .collect();
    while let Some((stmt, budget)) = queue.pop_front() {
        if budget.get() <= 0 {
            break;
        }
        match stmt {
            Statement::Call(call) => {
                let mut callee_info;
                let mut callee;
                let mut visited: HashSet<ID> = HashSet::new();
                // Special case: A circular chain of calls, which would never decrease the budget
                loop {
                    visited.insert(call.label.id);
                    callee_info = def_map.get(&call.label).unwrap();
                    callee = defs[callee_info.index].clone();
                    let Statement::Call(chain_call) = &callee.body else {
                        break;
                    };
                    if visited.contains(&chain_call.label.id) {
                        budget.remaining.replace(0);
                        break;
                    }
                    let arg_iter = chain_call.args.bindings.iter().map(|a| a.var.clone());
                    let param_id_iter = callee.context.bindings.iter().map(|p| p.var.id);
                    let subst: Vec<(ID, Identifier)> = param_id_iter.zip(arg_iter).collect();
                    *call = chain_call.clone().subst_sim(&subst);
                }

                if callee_info.len <= budget.get() {
                    let arg_iter = call.args.bindings.iter().map(|a| a.var.clone());
                    let param_id_iter = callee.context.bindings.iter().map(|p| p.var.id);
                    let subst: Vec<(ID, Identifier)> = param_id_iter.zip(arg_iter).collect();
                    let subst_body = callee.body.subst_sim(&subst);
                    *stmt = subst_body.uniquify_bound_vars(&mut HashMap::new(), max_id);
                    queue.push_back((stmt, budget));
                }
            }
            Statement::Create(create) => {
                budget.decr();
                for clause in create.clauses.iter_mut() {
                    let body: &mut Statement = Rc::make_mut(&mut clause.body);
                    queue.push_back((body, budget.clone()));
                }
                let next: &mut Statement = Rc::make_mut(&mut create.next);
                queue.push_back((next, budget));
            }
            Statement::Switch(switch) => {
                budget.decr();
                for clause in switch.clauses.iter_mut() {
                    let body: &mut Statement = Rc::make_mut(&mut clause.body);
                    queue.push_back((body, budget.clone()));
                }
            }
            Statement::IfC(ifc) => {
                budget.decr();
                let thn: &mut Statement = Rc::make_mut(&mut ifc.thenc);
                let els: &mut Statement = Rc::make_mut(&mut ifc.elsec);
                queue.push_back((thn, budget.clone()));
                queue.push_back((els, budget.clone()));
            }
            Statement::Substitute(subst) => {
                budget.decr();
                let next: &mut Statement = Rc::make_mut(&mut subst.next);
                queue.push_back((next, budget));
            }
            Statement::Let(l) => {
                budget.decr();
                let next: &mut Statement = Rc::make_mut(&mut l.next);
                queue.push_back((next, budget));
            }
            Statement::Literal(lit) => {
                budget.decr();
                let next: &mut Statement = Rc::make_mut(&mut lit.next);
                queue.push_back((next, budget));
            }
            Statement::Op(op) => {
                budget.decr();
                let next: &mut Statement = Rc::make_mut(&mut op.next);
                queue.push_back((next, budget));
            }
            Statement::PrintI64(print) => {
                budget.decr();
                let next: &mut Statement = Rc::make_mut(&mut print.next);
                queue.push_back((next, budget));
            }
            Statement::Invoke(_) | Statement::Exit(_) | Statement::Unreachable(_) => {}
        }
    }

    queue_defs
}

use std::{
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
};

use axcut::{
    syntax::{Def, ID, Identifier, Statement},
    traits::substitution::Subst,
};

use crate::{
    inline::{AllowedGrowth, length::DefWithLen},
    uniquify_bound_vars::UniquifyBoundVars,
};

/// Inlines into definitions up to a certain size limit using BFS
pub fn inline_bfs(
    def: &mut Def,
    defs: &[Def],
    def_map: &HashMap<Identifier, DefWithLen>,
    max_id: &mut usize,
    allowed_growth: AllowedGrowth,
) {
    let mut queue = VecDeque::new();
    queue.push_back((&mut def.body, allowed_growth));
    while let Some((stmt, allowed_growth)) = queue.pop_front() {
        if allowed_growth.get() < 0 {
            continue;
        }
        match stmt {
            Statement::Call(call) => {
                let mut callee_info;
                let mut callee;
                let mut visited: HashSet<Identifier> = HashSet::new();
                let mut cycle = false;
                // Special case: A circular chain of calls, which would never decrease the budget
                loop {
                    visited.insert(call.label.clone());
                    callee_info = def_map.get(&call.label).unwrap();
                    callee = defs[callee_info.index].clone();
                    let Statement::Call(chain_call) = &callee.body else {
                        break;
                    };
                    if visited.contains(&chain_call.label) {
                        cycle = true;
                        break;
                    }
                    let arg_iter = call.args.bindings.iter().map(|a| a.var.clone());
                    let param_id_iter = callee.context.bindings.iter().map(|p| p.var.id);
                    let subst: Vec<(ID, Identifier)> = param_id_iter.zip(arg_iter).collect();
                    *call = chain_call.clone().subst_sim(&subst);
                }

                let growth = callee_info.len - 1;
                if growth <= allowed_growth.get() {
                    allowed_growth.sub(growth);
                    let arg_iter = call.args.bindings.iter().map(|a| a.var.clone());
                    let param_id_iter = callee.context.bindings.iter().map(|p| p.var.id);
                    let subst: Vec<(ID, Identifier)> = param_id_iter.zip(arg_iter).collect();
                    let mut renaming = HashMap::from_iter(subst);
                    let unique_body = callee.body.uniquify_bound_vars_and(&mut renaming, max_id);
                    *stmt = unique_body;
                    if !cycle {
                        queue.push_back((stmt, allowed_growth));
                    }
                }
            }
            Statement::Create(create) => {
                for clause in create.clauses.iter_mut() {
                    let body: &mut Statement = Rc::make_mut(&mut clause.body);
                    queue.push_back((body, allowed_growth.clone()));
                }
                let next: &mut Statement = Rc::make_mut(&mut create.next);
                queue.push_back((next, allowed_growth));
            }
            Statement::Switch(switch) => {
                for clause in switch.clauses.iter_mut() {
                    let body: &mut Statement = Rc::make_mut(&mut clause.body);
                    queue.push_back((body, allowed_growth.clone()));
                }
            }
            Statement::IfC(ifc) => {
                let thn: &mut Statement = Rc::make_mut(&mut ifc.thenc);
                let els: &mut Statement = Rc::make_mut(&mut ifc.elsec);
                queue.push_back((thn, allowed_growth.clone()));
                queue.push_back((els, allowed_growth.clone()));
            }
            Statement::Substitute(subst) => {
                let next: &mut Statement = Rc::make_mut(&mut subst.next);
                queue.push_back((next, allowed_growth));
            }
            Statement::Let(l) => {
                let next: &mut Statement = Rc::make_mut(&mut l.next);
                queue.push_back((next, allowed_growth));
            }
            Statement::Literal(lit) => {
                let next: &mut Statement = Rc::make_mut(&mut lit.next);
                queue.push_back((next, allowed_growth));
            }
            Statement::Op(op) => {
                let next: &mut Statement = Rc::make_mut(&mut op.next);
                queue.push_back((next, allowed_growth));
            }
            Statement::PrintI64(print) => {
                let next: &mut Statement = Rc::make_mut(&mut print.next);
                queue.push_back((next, allowed_growth));
            }
            Statement::Invoke(_) | Statement::Exit(_) | Statement::Unreachable(_) => {}
        }
    }
}

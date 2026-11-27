use axcut::{syntax::{Def, ID, Identifier, Prog, Statement}, traits::substitution::Subst};
use std::{collections::{HashMap, VecDeque}, rc::Rc};

use super::{Budget, DefInfo, Length, UniquifyBoundVars};

// TODO: check if make_mut clones here
// TODO: one statement def call cycles :(
// TODO: uniquify body when inlining, as unique idents are an invariant
fn inline_bfs(defs: &Vec<Def>, def_map: &HashMap<Identifier, DefInfo>, max_id: &mut usize) -> Vec<Def> {
    // TODO: This line makes the pass do way more work
    let mut queue_defs = defs.clone();
    let mut queue: VecDeque<(&mut Statement, Budget)> =
        queue_defs.iter_mut().map(|d| (&mut d.body, Budget::new(1000))).collect();
    while let Some((stmt, budget)) = queue.pop_front() {
        match stmt {
            Statement::Call(call) => {
                let callee_info = def_map.get(&call.label).unwrap();
                let callee = defs[callee_info.index].clone();
                if callee_info.len <= budget.get() {
                    let arg_iter = call.args.bindings.iter().map(|a| a.var.clone());
                    let param_id_iter = callee.context.bindings.iter().map(|p| p.var.id);
                    let subst: Vec<(ID, Identifier)> = param_id_iter.zip(arg_iter).collect();
                    let subst_body = callee.body.subst_sim(&subst); 
                    *stmt = subst_body.uniquify_bound_vars(&mut HashMap::new(), max_id);
                    queue.push_back((stmt, budget));
                }
            },
            Statement::Create(create) => {
                budget.decr();
                for clause in create.clauses.iter_mut() {
                    let body: &mut Statement = Rc::make_mut(&mut clause.body);
                    queue.push_back((body, budget.clone()));
                }
                let next: &mut Statement = Rc::make_mut(&mut create.next);
                queue.push_back((next, budget));
            },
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
            Statement::Invoke(_) | Statement::Exit(_) => {}
        }
    }

    queue_defs
}

/// Inlines into definitions up to a certain size limit
pub fn inline(prog: &mut Prog) {
    prog.use_defs_and_max_id(|defs, mut max_id| {
        let mut def_map: HashMap<Identifier, DefInfo> = HashMap::with_capacity(defs.len());
        def_map.extend(defs.iter().enumerate().map(|(i, def)| {
            let len = def.body.len();
            (def.name.clone(), DefInfo { index: i, len })
        }));

        let inlined_defs = inline_bfs(&defs, &def_map, &mut max_id);
        (inlined_defs, max_id)
    });
}

use std::{cell::Cell, collections::{HashMap, HashSet}, rc::Rc};

use axcut::syntax::{ID, Identifier, Statement, names::fresh_identifier, statements::Clause};

pub mod program;

#[derive(Clone)]
struct Budget {
    remaining: Rc<Cell<i32>>
}

impl Budget {
    fn new(init: i32) -> Budget {
        Budget{ remaining: Rc::new(Cell::new(init)) }
    }

    fn decr(&self) {
        self.remaining.replace(self.remaining.get() - 1);
    }

    fn get(&self) -> i32 {
        self.remaining.get()
    }
}

struct DefInfo {
    index: usize,
    len: i32
}

trait Length {
    fn len(&self) -> i32;
}

impl Length for Statement {
    fn len(&self) -> i32 {
        match self {
            Statement::Substitute(subst) => 1 + subst.next.len(),
            Statement::Create(create) => {
                let clause_len: i32 = create.clauses.iter().map(|c| c.body.len()).sum();
                1 + clause_len + create.next.len()
            }
            Statement::Switch(switch) => {
                let clause_len: i32 = switch.clauses.iter().map(|c| c.body.len()).sum(); 
                1 + clause_len
            }
            Statement::IfC(ifc) => 1 + ifc.thenc.len() + ifc.elsec.len(),
            Statement::Let(l) => 1 + l.next.len(),
            Statement::Literal(lit) => 1 + lit.next.len(),
            Statement::Op(op) => 1 + op.next.len(),
            Statement::PrintI64(print) => 1 + print.next.len(),
            Statement::Call(_) | Statement::Exit(_) | Statement::Invoke(_) => 1
        }
    }
}

type Renaming = HashMap<ID, Identifier>;

trait UniquifyBoundVars {
    fn uniquify_bound_vars(self, renaming: &mut Renaming, max_id: &mut usize) -> Self;
}

fn apply_renaming(to_rename: Vec<&mut Identifier>, renaming: &Renaming) {
    for id in to_rename {
        if let Some(new) = renaming.get(&id.id) {
            *id = new.clone();
        }
    }
}

fn rename_free_vars(
    free_vars: Option<HashSet<ID>>,
    renaming: &Renaming,
) -> Option<HashSet<ID>> {
    free_vars.map(|set| {
        set.into_iter()
            .map(|id| match renaming.get(&id) {
                Some(new) => new.id.clone(),
                None => id,
            })
            .collect()
    })
}

fn fresh_binder(binder: &mut Identifier, renaming: &mut Renaming, max_id: &mut usize) {
    let fresh = fresh_identifier(max_id, &binder.name);
    renaming.insert(binder.id.clone(), fresh.clone());
    *binder = fresh;
}

impl UniquifyBoundVars for Clause {
    fn uniquify_bound_vars(mut self, renaming: &mut Renaming, max_id: &mut usize) -> Clause {
        for v in self.context.iter_vars_mut() {
            fresh_binder(v, renaming, max_id);
        }
        self.body = self.body.uniquify_bound_vars(renaming, max_id);
        self
    }
}

impl UniquifyBoundVars for Statement {
    fn uniquify_bound_vars(self, renaming: &mut Renaming, max_id: &mut usize) -> Statement {
        match self {
            Statement::Literal(mut lit) => {
                fresh_binder(&mut lit.var, renaming, max_id);
                lit.next = lit.next.uniquify_bound_vars(renaming, max_id);
                lit.free_vars_next = rename_free_vars(lit.free_vars_next, renaming);
                lit.into()
            }
            Statement::Let(mut l) => {
                apply_renaming(l.args.iter_vars_mut().collect(), renaming);
                fresh_binder(&mut l.var, renaming, max_id);
                l.next = l.next.uniquify_bound_vars(renaming, max_id);
                l.free_vars_next = rename_free_vars(l.free_vars_next, renaming);
                l.into()
            }
            Statement::Call(mut call) => {
                apply_renaming(call.args.iter_vars_mut().collect(), renaming);
                call.into()
            }
            Statement::Exit(mut exit) => {
                apply_renaming(vec![&mut exit.var], renaming);
                exit.into()
            }
            Statement::IfC(mut i) => {
                let mut uses = vec![&mut i.fst];
                if let Some(snd) = i.snd.as_mut() {
                    uses.push(snd);
                }
                apply_renaming(uses, renaming);
                i.thenc = i.thenc.uniquify_bound_vars(renaming, max_id);
                i.elsec = i.elsec.uniquify_bound_vars(renaming, max_id);
                i.into()
            }
            Statement::Invoke(mut inv) => {
                apply_renaming(vec![&mut inv.var], renaming);
                apply_renaming(inv.args.iter_vars_mut().collect(), renaming);
                inv.into()
            }
            Statement::Op(mut o) => {
                apply_renaming(vec![&mut o.fst, &mut o.snd], renaming);
                fresh_binder(&mut o.var, renaming, max_id);
                o.next = o.next.uniquify_bound_vars(renaming, max_id);
                o.free_vars_next = rename_free_vars(o.free_vars_next, renaming);
                o.into()
            }
            Statement::PrintI64(mut p) => {
                apply_renaming(vec![&mut p.var], renaming);
                p.next = p.next.uniquify_bound_vars(renaming, max_id);
                p.free_vars_next = rename_free_vars(p.free_vars_next, renaming);
                p.into()
            }
            Statement::Substitute(mut s) => {
                apply_renaming(s.rearrange.iter_mut().map(|(_, old)| old).collect(), renaming);
                for (binding, _) in s.rearrange.iter_mut() {
                    fresh_binder(&mut binding.var, renaming, max_id);
                }
                s.next = s.next.uniquify_bound_vars(renaming, max_id);
                s.into()
            }
            Statement::Create(mut c) => {
                if let Some(ctx) = c.context.as_mut() {
                    apply_renaming(ctx.iter_vars_mut().collect(), renaming);
                }
                fresh_binder(&mut c.var, renaming, max_id);
                c.clauses = c
                    .clauses
                    .into_iter()
                    .map(|cl| cl.uniquify_bound_vars(renaming, max_id))
                    .collect();
                c.next = c.next.uniquify_bound_vars(renaming, max_id);
                c.free_vars_clauses = rename_free_vars(c.free_vars_clauses, renaming);
                c.free_vars_next = rename_free_vars(c.free_vars_next, renaming);
                c.into()
            }
            Statement::Switch(mut sw) => {
                apply_renaming(vec![&mut sw.var], renaming);
                sw.clauses = sw
                    .clauses
                    .into_iter()
                    .map(|cl| cl.uniquify_bound_vars(renaming, max_id))
                    .collect();
                sw.free_vars_clauses = rename_free_vars(sw.free_vars_clauses, renaming);
                sw.into()
            }
        }
    }
}

impl UniquifyBoundVars for Rc<Statement> {
    fn uniquify_bound_vars(self, renaming: &mut Renaming, max_id: &mut usize) -> Rc<Statement> {
        Rc::new(Rc::unwrap_or_clone(self).uniquify_bound_vars(renaming, max_id))
    }
}
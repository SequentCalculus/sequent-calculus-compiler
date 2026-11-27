use std::{cell::Cell, collections::HashMap, rc::Rc};

use axcut::syntax::{Def, ID, Identifier, Statement::{self, Literal}, names::fresh_identifier};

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

trait UniquifyBoundVars {
    fn uniquify_bound_vars(self, renaming: &mut HashMap<Identifier, Identifier>, max_id: &mut usize) -> Self;
}

fn apply_renaming(to_rename: Vec<&mut Identifier>, renaming: &HashMap<Identifier, Identifier>) {
    
}

impl UniquifyBoundVars for Statement {
    fn uniquify_bound_vars(self, renaming: &mut HashMap<Identifier, Identifier>, max_id: &mut usize) -> Statement {
        match self {
            Statement::Literal(mut lit) => {
                let fresh = fresh_identifier(max_id, &lit.var.name);
                renaming.insert(lit.var.clone(), fresh.clone());
                lit.var = fresh;
                lit.next = lit.next.uniquify_bound_vars(renaming, max_id);
                lit.into()
            }
            Statement::Let(mut l) => {
                let fresh = fresh_identifier(max_id, &l.var.name);
                renaming.insert(l.var.clone(), fresh.clone());
                l.var = fresh;
                apply_renaming(l.args.iter_vars_mut().collect(), renaming);
                l.next = l.next.uniquify_bound_vars(renaming, max_id);
                l.into()
            }
            _ => unimplemented!()
        }
    }
}

impl UniquifyBoundVars for Rc<Statement> {
    fn uniquify_bound_vars(self, renaming: &mut HashMap<Identifier, Identifier>, max_id: &mut usize) -> Rc<Statement> {
        Rc::new(Rc::unwrap_or_clone(self).uniquify_bound_vars(renaming, max_id))
    }
}
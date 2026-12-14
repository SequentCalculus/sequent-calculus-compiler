use axcut::syntax::{Def, Identifier, Statement, statements::Clause};
use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
};

type Tag = Identifier;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Value {
    Wire(Identifier),
    Create(Identifier),
    Xtor(Tag, Vec<Identifier>),
    Lit(i64),
}

#[derive(Default)]
pub struct Flow {
    pub from: HashMap<Identifier, HashSet<Value>>,
    // `Clause`s do not and should not implement Hash, so we use this
    pub create_clauses: HashMap<Identifier, Vec<Clause>>,
}

impl Flow {
    fn insert(&mut self, var: &Identifier, value: Value) {
        self.from.insert(var.clone(), HashSet::from([value]));
    }
}

type Params = HashMap<Identifier, Vec<Identifier>>;

fn collect_flow(stmt: &Statement, params: &Params, flow: &mut Flow) {
    match stmt {
        Statement::Substitute(_) => panic!("Optimizations only before linearize"),
        Statement::Call(call) => {
            for (param, arg) in params[&call.label].iter().zip(call.args.vars()) {
                flow.from
                    .entry(param.clone())
                    .or_default()
                    .insert(Value::Wire(arg));
            }
        }
        Statement::Literal(lit) => {
            flow.insert(&lit.var, Value::Lit(lit.lit));
            collect_flow(&lit.next, params, flow)
        }
        Statement::Let(l) => {
            flow.insert(&l.var, Value::Xtor(l.tag.clone(), l.args.vars()));
            collect_flow(&l.next, params, flow)
        }
        Statement::Switch(switch) => {
            for clause in &switch.clauses {
                collect_flow(&clause.body, params, flow);
            }
        }
        Statement::Create(create) => {
            flow.insert(&create.var, Value::Create(create.var.clone()));
            flow.create_clauses
                .insert(create.var.clone(), create.clauses.clone());
            for clause in &create.clauses {
                collect_flow(&clause.body, params, flow);
            }
            collect_flow(&create.next, params, flow)
        }
        Statement::IfC(ifc) => {
            collect_flow(&ifc.thenc, params, flow);
            collect_flow(&ifc.elsec, params, flow)
        }
        Statement::Op(op) => collect_flow(&op.next, params, flow),
        Statement::PrintI64(print) => collect_flow(&print.next, params, flow),
        Statement::Exit(_) | Statement::Unreachable(_) | Statement::Invoke(_) => {}
    }
}

pub fn flow(defs: &[Def]) -> Flow {
    let params = defs
        .iter()
        .map(|def| (def.name.clone(), def.context.vars()))
        .collect();
    let mut flow = Flow::default();
    for def in defs {
        collect_flow(&def.body, &params, &mut flow);
    }
    flow
}

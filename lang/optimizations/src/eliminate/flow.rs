use axcut::syntax::{Def, ID, Identifier, Statement, statements::Clause};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

use crate::eliminate::flow::Value::*;

type Tag = Identifier;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Unknown,
    Create(Vec<Clause>),
    Xtor(Tag, Vec<Identifier>),
    Lit(i64),
}

pub type Flow = HashMap<ID, Rc<Value>>;

#[derive(Default)]
struct ConvolutedFlow {
    direct: Flow,
    convoluted: HashMap<ID, HashSet<ID>>,
}

pub fn flow(defs: &[Def]) -> Flow {
    let params = defs
        .iter()
        .map(|def| (def.name.clone(), def.context.iter_ids().collect()))
        .collect();
    let mut convoluted_flow = ConvolutedFlow::default();
    for param in defs[0].context.iter_ids() {
        convoluted_flow.direct.insert(param, Rc::new(Unknown));
    }

    for def in defs {
        collect_flow(&def.body, &params, &mut convoluted_flow);
    }

    collapse_flow(convoluted_flow)
}

type Params = HashMap<Identifier, Vec<ID>>;

fn collect_flow(stmt: &Statement, params: &Params, flow: &mut ConvolutedFlow) {
    match stmt {
        Statement::Substitute(_) => panic!("Optimizations only before linearize"),
        Statement::Call(call) => {
            for (param, arg) in params[&call.label].iter().zip(call.args.iter_ids()) {
                flow.convoluted.entry(*param).or_default().insert(arg);
            }
        }
        Statement::Literal(lit) => {
            flow.direct.insert(lit.var.id, Rc::new(Lit(lit.lit)));
            collect_flow(&lit.next, params, flow)
        }
        Statement::Let(l) => {
            flow.direct
                .insert(l.var.id, Rc::new(Xtor(l.tag.clone(), l.args.vars())));
            collect_flow(&l.next, params, flow)
        }
        Statement::Switch(switch) => {
            for clause in &switch.clauses {
                collect_clause_flow(clause, params, flow)
            }
        }
        Statement::Create(create) => {
            // cheap, only leaf statements after lifting
            flow.direct
                .insert(create.var.id, Rc::new(Create(create.clauses.clone())));
            for clause in &create.clauses {
                collect_clause_flow(clause, params, flow)
            }
            collect_flow(&create.next, params, flow)
        }
        Statement::IfC(ifc) => {
            collect_flow(&ifc.thenc, params, flow);
            collect_flow(&ifc.elsec, params, flow)
        }
        Statement::Op(op) => {
            flow.direct.insert(op.var.id, Rc::new(Unknown));
            collect_flow(&op.next, params, flow)
        }
        Statement::PrintI64(print) => collect_flow(&print.next, params, flow),
        Statement::Exit(_) | Statement::Unreachable(_) | Statement::Invoke(_) => {}
    }
}

fn collect_clause_flow(clause: &Clause, params: &Params, flow: &mut ConvolutedFlow) {
    for param in clause.context.iter_ids() {
        flow.direct.insert(param, Rc::new(Unknown));
    }
    collect_flow(&clause.body, params, flow);
}

fn collapse_flow(flow: ConvolutedFlow) -> Flow {
    let mut reversed_edges: HashMap<ID, HashSet<ID>> = HashMap::new();
    for (flows_into, from) in flow.convoluted {
        for new_source in from {
            reversed_edges
                .entry(new_source)
                .or_default()
                .insert(flows_into);
        }
    }
    let mut collapsed = flow.direct.clone();
    for (id, value) in flow.direct {
        reaches(id, value, &reversed_edges, &mut collapsed)
    }
    collapsed
}

fn reaches(id: ID, value: Rc<Value>, edges: &HashMap<ID, HashSet<ID>>, collapsed: &mut Flow) {
    let Some(neighbors) = edges.get(&id) else {
        return;
    };
    for &neighbor in neighbors {
        let mut already_visited = false;
        collapsed
            .entry(neighbor)
            .and_modify(|existing_value| {
                if **existing_value == Unknown || *value == **existing_value {
                    already_visited = true;
                } else {
                    // value != existing_value
                    *existing_value = Rc::new(Unknown)
                }
            })
            .or_insert(Rc::clone(&value));
        if !already_visited {
            reaches(neighbor, Rc::clone(&value), edges, collapsed);
        }
    }
}

#[cfg(test)]
mod tests {
    use axcut_macros::id;

    use super::*;

    const X: ID = 1;
    const Y: ID = 2;
    const Z: ID = 3;
    const A: ID = 4;

    #[test]
    fn shorten_chain() {
        let direct = HashMap::from([(Z, Rc::new(Lit(42)))]);
        let convoluted = HashMap::from([(X, HashSet::from([Y])), (Y, HashSet::from([Z]))]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        let expected_flow = HashMap::from([
            (X, Rc::new(Lit(42))),
            (Y, Rc::new(Lit(42))),
            (Z, Rc::new(Lit(42))),
        ]);
        assert_eq!(collapsed, expected_flow);
    }

    #[test]
    fn cyclic_but_known() {
        let known_xtor = || Rc::new(Xtor(id!("xtor"), vec![id!("arg1"), id!("arg2")]));
        let direct = HashMap::from([(A, known_xtor())]);
        let convoluted = HashMap::from([
            (X, HashSet::from([Y])),
            (Y, HashSet::from([Z])),
            (Z, HashSet::from([X, A])),
        ]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        let expected_flow = HashMap::from([
            (X, known_xtor()),
            (Y, known_xtor()),
            (Z, known_xtor()),
            (A, known_xtor()),
        ]);
        assert_eq!(collapsed, expected_flow)
    }

    #[test]
    fn equal_known_values_stay_known() {
        let direct = HashMap::from([(Y, Rc::new(Lit(42))), (Z, Rc::new(Lit(42)))]);
        let convoluted = HashMap::from([(X, HashSet::from([Y, Z]))]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        assert_eq!(*collapsed[&X], Lit(42));
    }

    #[test]
    fn different_known_values_become_unknown() {
        let direct = HashMap::from([(Y, Rc::new(Lit(1))), (Z, Rc::new(Lit(2)))]);
        let convoluted = HashMap::from([(X, HashSet::from([Y, Z]))]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        assert_eq!(*collapsed[&X], Unknown);
    }

    #[test]
    fn unknown_and_known_become_unknown() {
        let direct = HashMap::from([(Y, Rc::new(Unknown)), (Z, Rc::new(Lit(42)))]);
        let convoluted = HashMap::from([(X, HashSet::from([Y, Z]))]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        assert_eq!(*collapsed[&X], Unknown);
    }
}

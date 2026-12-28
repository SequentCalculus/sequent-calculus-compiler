use axcut::syntax::{Def, Identifier, Statement, statements::Clause};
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

pub type Flow = HashMap<Identifier, Rc<Value>>;

#[derive(Default)]
struct ConvolutedFlow {
    direct: Flow,
    convoluted: HashMap<Identifier, HashSet<Identifier>>,
}

pub fn flow(defs: &[Def]) -> Flow {
    let params = defs
        .iter()
        .map(|def| (def.name.clone(), def.context.vars()))
        .collect();
    let mut convoluted_flow = ConvolutedFlow::default();
    for def in defs {
        collect_flow(&def.body, &params, &mut convoluted_flow);
    }

    // make sure that functions that have no call-sites (e.g. main)
    // still have flow-entries for their parameters
    for def in defs {
        for param in def.context.iter_vars() {
            if !convoluted_flow.convoluted.contains_key(param) {
                convoluted_flow.direct.insert(param.clone(), Rc::new(Unknown));
            }
        }
    }

    collapse_flow(convoluted_flow)
}

type Params = HashMap<Identifier, Vec<Identifier>>;

fn collect_flow(stmt: &Statement, params: &Params, flow: &mut ConvolutedFlow) {
    match stmt {
        Statement::Substitute(_) => panic!("Optimizations only before linearize"),
        Statement::Call(call) => {
            for (param, arg) in params[&call.label].iter().zip(call.args.vars()) {
                flow.convoluted.entry(param.clone()).or_default().insert(arg);
            }
        }
        Statement::Literal(lit) => {
            flow.direct.insert(lit.var.clone(), Rc::new(Lit(lit.lit)));
            collect_flow(&lit.next, params, flow)
        }
        Statement::Let(l) => {
            flow.direct.insert(l.var.clone(), Rc::new(Xtor(l.tag.clone(), l.args.vars())));
            collect_flow(&l.next, params, flow)
        }
        Statement::Switch(switch) => {
            for clause in &switch.clauses {
                collect_clause_flow(clause, params, flow)
            }
        }
        Statement::Create(create) => {
            // cheap, only leaf statements after lifting
            flow.direct.insert(create.var.clone(), Rc::new(Create(create.clauses.clone())));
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
            flow.direct.insert(op.var.clone(), Rc::new(Unknown));
            collect_flow(&op.next, params, flow)
        }
        Statement::PrintI64(print) => collect_flow(&print.next, params, flow),
        Statement::Exit(_) | Statement::Unreachable(_) | Statement::Invoke(_) => {}
    }
}

fn collect_clause_flow(clause: &Clause, params: &Params, flow: &mut ConvolutedFlow) {
    for param in clause.context.iter_vars() {
        flow.direct.insert(param.clone(), Rc::new(Unknown));
    }
    collect_flow(&clause.body, params, flow);
}

fn collapse_flow(flow: ConvolutedFlow) -> Flow {
    let mut reversed_edges: HashMap<Identifier, HashSet<Identifier>> = HashMap::new();
    for (flows_into, from) in flow.convoluted {
        for new_source in from {
            reversed_edges
                .entry(new_source)
                .or_default()
                .insert(flows_into.clone());
        }
    }
    let mut collapsed: Flow = flow.direct.iter().map(|(i, v)| (i.clone(), Rc::clone(v))).collect();
    for (i, value) in flow.direct {
        reaches(&i, value.clone(), &mut reversed_edges, &mut collapsed)
    }
    collapsed
}

fn reaches(
    ident: &Identifier,
    value: Rc<Value>,
    edges: &HashMap<Identifier, HashSet<Identifier>>,
    collapsed: &mut HashMap<Identifier, Rc<Value>>,
) {
    let Some(neighbors) = edges.get(&ident) else {
        return;
    };
    for neighbor in neighbors {
        let mut already_visited = false;
        collapsed
            .entry(neighbor.clone())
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
            reaches(&neighbor, Rc::clone(&value), edges, collapsed);
        }
    }
}

#[cfg(test)]
mod tests {
    use axcut_macros::id;

    use super::*;

    fn x() -> Identifier {
        id!("x")
    }
    fn y() -> Identifier {
        id!("y")
    }
    fn z() -> Identifier {
        id!("z")
    }
    fn a() -> Identifier {
        id!("a")
    }
    fn b() -> Identifier {
        id!("b")
    }

    #[test]
    fn shorten_chain() {
        let direct = HashMap::from([(z(), Rc::new(Lit(42)))]);
        let convoluted = HashMap::from([(x(), HashSet::from([y()])), (y(), HashSet::from([z()]))]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        let expected_flow = HashMap::from([
            (x(), Rc::new(Lit(42))),
            (y(), Rc::new(Lit(42))),
            (z(), Rc::new(Lit(42))),
        ]);
        assert_eq!(collapsed, expected_flow);
    }

    #[test]
    fn cyclic_but_known() {
        let known_xtor = || Xtor(id!("xtor"), vec![id!("arg1"), id!("arg2")]);
        let direct = HashMap::from([(a(), Rc::new(known_xtor()))]);
        let convoluted = HashMap::from([
            (x(), HashSet::from([y()])),
            (y(), HashSet::from([z()])),
            (z(), HashSet::from([x(), a()])),
        ]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        let expected_flow = HashMap::from([
            (x(), Rc::new(known_xtor())),
            (y(), Rc::new(known_xtor())),
            (z(), Rc::new(known_xtor())),
            (a(), Rc::new(known_xtor())),
        ]);
        assert_eq!(collapsed, expected_flow)
    }

    #[test]
    fn equal_known_values_stay_known() {
        let direct = HashMap::from([(y(), Rc::new(Lit(42))), (z(), Rc::new(Lit(42)))]);
        let convoluted = HashMap::from([(x(), HashSet::from([y(), z()]))]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        assert_eq!(*collapsed[&x()], Lit(42));
    }

    #[test]
    fn different_known_values_become_unknown() {
        let direct = HashMap::from([(y(), Rc::new(Lit(1))), (z(), Rc::new(Lit(2)))]);
        let convoluted = HashMap::from([(x(), HashSet::from([y(), z()]))]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        assert_eq!(*collapsed[&x()], Unknown);
    }

    #[test]
    fn unknown_and_known_become_unknown() {
        let direct = HashMap::from([(y(), Rc::new(Unknown)), (z(), Rc::new(Lit(42)))]);
        let convoluted = HashMap::from([(x(), HashSet::from([y(), z()]))]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        assert_eq!(*collapsed[&x()], Unknown);
    }

    #[test]
    fn wires_short_circuit() {
        let direct = HashMap::from([
            (z(), Rc::new(Lit(42))),
            (a(), Rc::new(Unknown)),
            (b(), Rc::new(Lit(42))),
        ]);
        let convoluted = HashMap::from([
            (x(), HashSet::from([y(), z()])),
            (y(), HashSet::from([a(), b()])),
        ]);
        let collapsed = collapse_flow(ConvolutedFlow { direct, convoluted });
        assert_eq!(*collapsed[&x()], Unknown);
    }
}

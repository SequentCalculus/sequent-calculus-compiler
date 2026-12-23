use axcut::syntax::{Def, Identifier, Statement, statements::Clause};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

use crate::eliminate::flow::{ConvolutedValue::*, Value::*};

type Tag = Identifier;

#[derive(Debug, Clone, PartialEq, Eq)]
enum ConvolutedValue {
    Simply(Value),
    Convoluted(HashSet<Identifier>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Unknown,
    Create(Vec<Clause>),
    Xtor(Tag, Vec<Identifier>),
    Lit(i64),
}

#[derive(Default)]
struct ConvolutedFlow {
    pub sources: HashMap<Identifier, ConvolutedValue>,
}

impl ConvolutedFlow {
    pub fn add_source(&mut self, var: &Identifier, value: ConvolutedValue) {
        if let Some(existing_value) = self.sources.remove(var) {
            if let Convoluted(idents) = value {
                if let Convoluted(existing_idents) = existing_value {
                    let union: HashSet<Identifier> =
                        idents.union(&existing_idents).cloned().collect();
                    self.sources.insert(var.clone(), Convoluted(union));
                } else {
                    panic!(
                        "Trying to add (un)known values {:?} to known value {:?}",
                        idents, existing_value
                    )
                }
            } else {
                panic!(
                    "Trying to add (un)known value {:?} to parameter {:?}",
                    value, var
                )
            }
        } else {
            self.sources.insert(var.clone(), value);
        }
    }
}

pub type Flow = HashMap<Identifier, Rc<Value>>;

pub fn flow(defs: &[Def]) -> Flow {
    let params = defs
        .iter()
        .map(|def| (def.name.clone(), def.context.vars()))
        .collect();
    let mut flow = ConvolutedFlow::default();
    for def in defs {
        collect_flow(&def.body, &params, &mut flow);
    }
    collapse_flow(flow)
}

type Params = HashMap<Identifier, Vec<Identifier>>;

fn collect_flow(stmt: &Statement, params: &Params, flow: &mut ConvolutedFlow) {
    match stmt {
        Statement::Substitute(_) => panic!("Optimizations only before linearize"),
        Statement::Call(call) => {
            for (param, arg) in params[&call.label].iter().zip(call.args.vars()) {
                flow.add_source(param, ConvolutedValue::Convoluted(HashSet::from([arg])));
            }
        }
        Statement::Literal(lit) => {
            flow.add_source(&lit.var, Simply(Lit(lit.lit)));
            collect_flow(&lit.next, params, flow)
        }
        Statement::Let(l) => {
            flow.add_source(&l.var, Simply(Xtor(l.tag.clone(), l.args.vars())));
            collect_flow(&l.next, params, flow)
        }
        Statement::Switch(switch) => {
            for clause in &switch.clauses {
                for param in clause.context.iter_vars() {
                    flow.add_source(param, Simply(Unknown));
                }
                collect_flow(&clause.body, params, flow);
            }
        }
        Statement::Create(create) => {
            flow.add_source(&create.var, Simply(Create(create.clauses.clone())));
            for clause in &create.clauses {
                for param in clause.context.iter_vars() {
                    flow.add_source(param, Simply(Unknown));
                }
                collect_flow(&clause.body, params, flow);
            }
            collect_flow(&create.next, params, flow)
        }
        Statement::IfC(ifc) => {
            collect_flow(&ifc.thenc, params, flow);
            collect_flow(&ifc.elsec, params, flow)
        }
        Statement::Op(op) => {
            flow.add_source(&op.var, Simply(Unknown));
            collect_flow(&op.next, params, flow)
        }
        Statement::PrintI64(print) => collect_flow(&print.next, params, flow),
        Statement::Exit(_) | Statement::Unreachable(_) | Statement::Invoke(_) => {}
    }
}

fn collapse_flow(flow: ConvolutedFlow) -> Flow {
    let (simple, convoluted): (
        Vec<(Identifier, ConvolutedValue)>,
        Vec<(Identifier, ConvolutedValue)>,
    ) = flow.sources.into_iter().partition(|(_, v)| match v {
        Simply(_) => true,
        Convoluted(..) => false,
    });
    let simple = simple
        .into_iter()
        .map(|(i, v)| {
            let Simply(value) = v else { unreachable!() };
            (i, Rc::new(value))
        })
        .collect::<Vec<_>>();
    let mut reversed_edges: HashMap<Identifier, HashSet<Identifier>> = HashMap::new();
    for wire in convoluted {
        let (new_target, Convoluted(idents)) = wire else {
            unreachable!()
        };
        for new_source in idents {
            reversed_edges
                .entry(new_source)
                .or_insert(HashSet::new())
                .insert(new_target.clone());
        }
    }
    let mut collapsed: Flow = HashMap::from_iter(simple.iter().cloned());
    for (i, value) in simple {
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
                if *value != **existing_value {
                    *existing_value = Rc::new(Unknown)
                } else {
                    already_visited = true;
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
        let sources = HashMap::from([
            (x(), Convoluted(HashSet::from([y()]))),
            (y(), Convoluted(HashSet::from([z()]))),
            (z(), Simply(Lit(42))),
        ]);
        let collapsed = collapse_flow(ConvolutedFlow { sources });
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
        let sources = HashMap::from([
            (x(), Convoluted(HashSet::from([y()]))),
            (y(), Convoluted(HashSet::from([z()]))),
            (z(), Convoluted(HashSet::from([x(), a()]))),
            (a(), Simply(known_xtor())),
        ]);
        let collapsed = collapse_flow(ConvolutedFlow { sources });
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
        let sources = HashMap::from([
            (x(), Convoluted(HashSet::from([y(), z()]))),
            (y(), Simply(Lit(42))),
            (z(), Simply(Lit(42))),
        ]);
        let collapsed = collapse_flow(ConvolutedFlow { sources });
        assert_eq!(*collapsed[&x()], Lit(42));
    }

    #[test]
    fn different_known_values_become_unknown() {
        let sources = HashMap::from([
            (x(), Convoluted(HashSet::from([y(), z()]))),
            (y(), Simply(Lit(1))),
            (z(), Simply(Lit(2))),
        ]);
        let collapsed = collapse_flow(ConvolutedFlow { sources });
        assert_eq!(*collapsed[&x()], Unknown);
    }

    #[test]
    fn unknown_and_known_become_unknown() {
        let sources = HashMap::from([
            (x(), Convoluted(HashSet::from([y(), z()]))),
            (y(), Simply(Unknown)),
            (z(), Simply(Lit(42))),
        ]);
        let collapsed = collapse_flow(ConvolutedFlow { sources });
        assert_eq!(*collapsed[&x()], Unknown);
    }

    #[test]
    fn wires_short_circuit() {
        let sources = HashMap::from([
            (x(), Convoluted(HashSet::from([y(), z()]))),
            (y(), Convoluted(HashSet::from([a(), b()]))),
            (z(), Simply(Lit(42))),
            (a(), Simply(Unknown)),
            (b(), Simply(Lit(42))),
        ]);
        let collapsed = collapse_flow(ConvolutedFlow { sources });
        assert_eq!(*collapsed[&x()], Unknown);
    }
}

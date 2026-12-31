use std::collections::{HashMap, HashSet};

use axcut::syntax::{Def, Identifier, Statement};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallGraph {
    pub callees: HashMap<Identifier, HashSet<Identifier>>,
    pub callers: HashMap<Identifier, HashSet<Identifier>>,
}

impl CallGraph {
    pub fn new(defs: &[Def]) -> Self {
        let mut callees: HashMap<Identifier, HashSet<Identifier>> = HashMap::new();
        let mut callers: HashMap<Identifier, HashSet<Identifier>> = defs
            .iter()
            .map(|def| (def.name.clone(), HashSet::new()))
            .collect();

        for def in defs {
            let mut current_callees = HashSet::new();
            collect_callees(&def.body, &mut current_callees);
            for callee in &current_callees {
                callers
                    .entry(callee.clone())
                    .or_default()
                    .insert(def.name.clone());
            }
            callees.insert(def.name.clone(), current_callees);
        }

        CallGraph { callees, callers }
    }
}

fn collect_callees(stmt: &Statement, callees: &mut HashSet<Identifier>) {
    match stmt {
        Statement::Call(call) => {
            callees.insert(call.label.clone());
        }
        Statement::Substitute(subst) => collect_callees(&subst.next, callees),
        Statement::Let(r#let) => collect_callees(&r#let.next, callees),
        Statement::Switch(switch) => {
            for clause in &switch.clauses {
                collect_callees(&clause.body, callees);
            }
        }
        Statement::Create(create) => {
            for clause in &create.clauses {
                collect_callees(&clause.body, callees);
            }
            collect_callees(&create.next, callees);
        }
        Statement::Literal(lit) => collect_callees(&lit.next, callees),
        Statement::Op(op) => collect_callees(&op.next, callees),
        Statement::PrintI64(print) => collect_callees(&print.next, callees),
        Statement::IfC(ifc) => {
            collect_callees(&ifc.thenc, callees);
            collect_callees(&ifc.elsec, callees);
        }
        Statement::Invoke(_) | Statement::Exit(_) | Statement::Unreachable(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axcut_macros::{bind, call, def, exit, id, lit};

    fn set(idents: &[&str]) -> HashSet<Identifier> {
        idents
            .iter()
            .map(|s| Identifier {
                name: s.to_string(),
                id: 0,
            })
            .collect()
    }

    #[test]
    fn mutual_recursion_and_unused() {
        let main = def!(id!("main"), [], call!(id!("a"), []));
        let a = def!(id!("a"), [], call!(id!("b"), []));
        let b = def!(id!("b"), [], call!(id!("a"), []));
        let c = def!(id!("c"), [], lit!(1, id!("x"), exit!(id!("x"))));
        let graph = CallGraph::new(&[main, a, b, c]);

        assert_eq!(graph.callees[&id!("main")], set(&["a"]));
        assert_eq!(graph.callees[&id!("a")], set(&["b"]));
        assert_eq!(graph.callees[&id!("c")], set(&[]));

        assert_eq!(graph.callers[&id!("main")], set(&[]));
        assert_eq!(graph.callers[&id!("a")], set(&["main", "b"]));
        assert_eq!(graph.callers[&id!("b")], set(&["a"]));
        assert_eq!(graph.callers[&id!("c")], set(&[]));
    }

    #[test]
    fn self_recursion() {
        let f = def!(
            id!("f"),
            [bind!(id!("x"))],
            call!(id!("f"), [bind!(id!("x"))])
        );
        let graph = CallGraph::new(&[f]);
        assert_eq!(graph.callees[&id!("f")], set(&["f"]));
        assert_eq!(graph.callers[&id!("f")], set(&["f"]));
    }
}

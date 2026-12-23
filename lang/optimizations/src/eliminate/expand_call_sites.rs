use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use axcut::syntax::{
    ContextBinding, Def, ID, Identifier, Statement, names::fresh_identifier, statements::Clause,
};
use axcut::traits::substitution::Subst;
use axcut::traits::typed_free_vars::TypedFreeVars;
use replace_with::replace_with_or_abort;

use crate::call_graph::CallGraph;

pub fn expand_definitions(defs: &mut Vec<Def>, max_id: &mut usize) {
    let indices: HashMap<Identifier, usize> = defs
        .iter()
        .enumerate()
        .map(|(i, def)| (def.name.clone(), i))
        .collect();
    let call_graph = CallGraph::new(defs);
    let mut expand_now: HashSet<usize> = indices.values().cloned().collect();
    let mut callers_to_expand: HashSet<usize> = HashSet::new();
    while !expand_now.is_empty() {
        let mut call_expansions: HashMap<Identifier, (usize, Vec<ContextBinding>)> = HashMap::new();
        for (_, def) in defs
            .iter_mut()
            .enumerate()
            .filter(|(i, _)| expand_now.contains(i))
        {
            let extra_params: Vec<ContextBinding> = free_vars(def).into_iter().collect();
            if !extra_params.is_empty() {
                def.context.bindings.extend(extra_params.clone());
                call_expansions
                    .insert(def.name.clone(), (def.context.bindings.len(), extra_params));
                let callers = &call_graph.callers[&def.name];
                for caller in callers {
                    callers_to_expand.insert(indices[&caller]);
                }
            }
        }
        for (_, def) in defs
            .iter_mut()
            .enumerate()
            .filter(|(i, _)| callers_to_expand.contains(i))
        {
            expand_call_sites(&mut def.body, &call_expansions);
        }
        expand_now = std::mem::take(&mut callers_to_expand);
    }

    // We need to rename the parameters to reestablish global uniqueness
    for def in defs.iter_mut() {
        let mut subst: Vec<(ID, Identifier)> = Vec::with_capacity(def.context.bindings.len());
        for var in def.context.iter_vars_mut() {
            let fresh = fresh_identifier(max_id, &var.name);
            subst.push((var.id, fresh.clone()));
            *var = fresh;
        }
        replace_with_or_abort(&mut def.body, |body| body.subst_sim(&subst));
    }
}

fn free_vars(def: &mut Def) -> BTreeSet<ContextBinding> {
    let mut free_vars = BTreeSet::new();
    def.body.typed_free_vars(&mut free_vars);
    free_vars
        .into_iter()
        .filter(|var| !def.context.bindings.contains(&var))
        .collect()
}

fn expand_call_sites(
    stmt: &mut Statement,
    expanded_defs: &HashMap<Identifier, (usize, Vec<ContextBinding>)>,
) {
    match stmt {
        Statement::Call(call) => {
            if let Some((param_size, potential_extra)) = expanded_defs.get(&call.label) {
                // Extra arguments this call site already passes from an earlier round.
                let already_passed = call.args.bindings.len().saturating_sub(*param_size);
                let actual_extra = potential_extra.iter().skip(already_passed);
                call.args.bindings.extend(actual_extra.cloned());
            }
        }
        Statement::Substitute(substitute) => {
            expand_call_sites(Rc::make_mut(&mut substitute.next), expanded_defs)
        }
        Statement::Let(r#let) => expand_call_sites(Rc::make_mut(&mut r#let.next), expanded_defs),
        Statement::Switch(switch) => expand_clauses(&mut switch.clauses, expanded_defs),
        Statement::Create(create) => {
            expand_clauses(&mut create.clauses, expanded_defs);
            expand_call_sites(Rc::make_mut(&mut create.next), expanded_defs);
        }
        Statement::Literal(lit) => expand_call_sites(Rc::make_mut(&mut lit.next), expanded_defs),
        Statement::Op(op) => expand_call_sites(Rc::make_mut(&mut op.next), expanded_defs),
        Statement::PrintI64(print) => {
            expand_call_sites(Rc::make_mut(&mut print.next), expanded_defs)
        }
        Statement::IfC(ifc) => {
            expand_call_sites(Rc::make_mut(&mut ifc.thenc), expanded_defs);
            expand_call_sites(Rc::make_mut(&mut ifc.elsec), expanded_defs);
        }
        Statement::Invoke(_) | Statement::Exit(_) | Statement::Unreachable(_) => {}
    }
}

fn expand_clauses(
    clauses: &mut [Clause],
    expanded_defs: &HashMap<Identifier, (usize, Vec<ContextBinding>)>,
) {
    for clause in clauses {
        expand_call_sites(Rc::make_mut(&mut clause.body), expanded_defs);
    }
}

#[cfg(test)]
mod tests {
    use crate::test_utils::assert_alpha_eq;

    use super::*;
    use axcut_macros::{bind, call, def, exit, id, lit, sum};

    #[test]
    fn call_chain() {
        let x = || id!("x", 1);
        let mut defs = Vec::from([
            def!(id!("main", 0), [], lit!(2, x(), call!(id!("f", 2), []))),
            def!(id!("f", 2), [], call!(id!("g", 3), [])),
            def!(id!("g", 3), [], exit!(x())),
        ]);
        expand_definitions(&mut defs, &mut 3);

        let expanded_defs = [
            def!(
                id!("main", 0),
                [],
                lit!(2, x(), call!(id!("f", 2), [bind!(x())]))
            ),
            def!(
                id!("f", 2),
                [bind!(id!("x", 4))],
                call!(id!("g", 3), [bind!(id!("x", 4))])
            ),
            def!(id!("g", 3), [bind!(id!("x", 5))], exit!(id!("x", 5))),
        ];
        assert_alpha_eq(&defs, &expanded_defs);
    }

    #[test]
    fn mutual_recursion() {
        let n = || id!("n", 1);
        let mut defs = Vec::from([
            def!(id!("main", 0), [], lit!(2, n(), call!(id!("f", 2), []))),
            def!(
                id!("f", 2),
                [],
                lit!(
                    1,
                    id!("one", 3),
                    sum!(n(), id!("one", 3), id!("a", 4), call!(id!("g", 5), []))
                )
            ),
            def!(id!("g", 5), [], call!(id!("f", 2), [])),
        ]);
        expand_definitions(&mut defs, &mut 5);

        let expanded_defs = [
            def!(
                id!("main", 0),
                [],
                lit!(2, n(), call!(id!("f", 2), [bind!(n())]))
            ),
            def!(
                id!("f", 2),
                [bind!(id!("n", 6))],
                lit!(
                    1,
                    id!("one", 3),
                    sum!(
                        id!("n", 6),
                        id!("one", 3),
                        id!("a", 4),
                        call!(id!("g", 5), [bind!(id!("n", 6))])
                    )
                )
            ),
            def!(
                id!("g", 5),
                [bind!(id!("n", 7))],
                call!(id!("f", 2), [bind!(id!("n", 7))])
            ),
        ];
        assert_alpha_eq(&defs, &expanded_defs);
    }
}

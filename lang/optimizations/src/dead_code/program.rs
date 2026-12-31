use std::collections::{BTreeSet, HashMap, HashSet};

use axcut::syntax::{Identifier, Prog};
use replace_with::replace_with_or_abort;

use crate::call_graph::CallGraph;

use super::{Usage, dead_bindings::RemoveDeadBindings, function_usages::FunctionUsages};

pub fn function_usages(prog: &Prog) -> HashMap<Identifier, Usage> {
    let defs = &prog.defs;
    let indices: HashMap<Identifier, usize> = defs
        .iter()
        .enumerate()
        .map(|(i, d)| (d.name.clone(), i))
        .collect();
    let entry = &defs[0];
    let mut usages = HashMap::from([(entry.name.clone(), Usage::Multiple)]);
    entry.body.function_usages(defs, &indices, &mut usages);
    usages
}

pub fn remove_dead_functions(prog: &mut Prog, usages: &HashMap<Identifier, Usage>) {
    prog.use_defs(|defs| {
        defs.into_iter()
            .filter(|d| usages.contains_key(&d.name))
            .collect()
    });
}

fn remove_dead_bindings(prog: &mut Prog) {
    prog.use_defs(|mut defs| {
        let indices: HashMap<Identifier, usize> = defs
            .iter()
            .enumerate()
            .map(|(i, def)| (def.name.clone(), i))
            .collect();
        let call_graph = CallGraph::new(&defs);
        let mut remove_in: Vec<usize> = (0..defs.len()).collect();
        let mut params_to_drop: HashMap<Identifier, Vec<usize>> = HashMap::new();
        while !remove_in.is_empty() {
            let mut next_round = BTreeSet::new();
            let mut new_dropped_params = HashMap::new();
            for (i, def) in defs
                .iter_mut()
                .enumerate()
                .filter(|(i, _)| remove_in.contains(i))
            {
                let mut free = HashSet::new();
                replace_with_or_abort(&mut def.body, |body| {
                    body.remove_dead_bindings(&mut free, &params_to_drop)
                });
                // We DO NOT drop parameters of main
                if i == 0 {
                    continue;
                }
                let dead_positions: Vec<usize> = def
                    .context
                    .bindings
                    .iter()
                    .enumerate()
                    .filter_map(|(i, param)| (!free.contains(&param.var.id)).then_some(i))
                    .collect();
                def.context
                    .bindings
                    .retain(|param| free.contains(&param.var.id));
                if !dead_positions.is_empty() {
                    new_dropped_params.insert(def.name.clone(), dead_positions);
                    let callers = &call_graph.callers[&def.name];
                    next_round.extend(callers.iter().map(|c| indices[c]));
                }
            }
            params_to_drop = new_dropped_params;
            remove_in = next_round.into_iter().collect();
        }

        defs
    });
}

pub fn remove_dead_code(prog: &mut Prog) -> HashMap<Identifier, Usage> {
    let usages = function_usages(prog);
    remove_dead_functions(prog, &usages);
    remove_dead_bindings(prog);
    // New dead functions could exist
    let usages = function_usages(prog);
    remove_dead_functions(prog, &usages);
    usages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::assert_eq_defs;
    use axcut_macros::{bind, call, clause, create, def, exit, id, letin, lit, prog, switch, ty};

    #[test]
    fn unused_transitive() {
        let main = def!(id!("main"), [], lit!(3, id!("x"), exit!(id!("x"))));
        let unused = def!(
            id!("u"),
            [bind!(id!("y"))],
            call!(id!("ubu"), [bind!(id!("y"))])
        );
        let used_by_unused = def!(
            id!("ubu"),
            [bind!(id!("z"))],
            call!(id!("u"), [bind!(id!("z"))])
        );
        let mut prog = prog!([main.clone(), unused, used_by_unused]);
        let expected = prog!([main]);
        let usages = function_usages(&prog);
        remove_dead_functions(&mut prog, &usages);
        assert_eq!(usages, HashMap::from([(id!("main"), Usage::Multiple)]));
        assert_eq!(prog, expected);
    }

    #[test]
    fn used_once_transitive() {
        let main = def!(id!("main"), [], call!(id!("a"), []));
        let a = def!(id!("a"), [], call!(id!("b"), []));
        let b = def!(id!("b"), [], call!(id!("c"), []));
        let c = def!(id!("c"), [], lit!(42, id!("x"), exit!(id!("x"))));
        let prog = prog!([main, a, b, c]);
        let usages = function_usages(&prog);
        let expected_usages = HashMap::from([
            (id!("main"), Usage::Multiple),
            (id!("a"), Usage::Once),
            (id!("b"), Usage::Once),
            (id!("c"), Usage::Once),
        ]);
        assert_eq!(usages, expected_usages);
    }

    #[test]
    fn mutual_rec() {
        let main = def!(id!("main"), [], call!(id!("a"), []));
        let a = def!(id!("a"), [], call!(id!("b"), []));
        let b = def!(id!("b"), [], call!(id!("a"), []));

        let mut prog = prog!([main.clone(), a, b]);
        let expected = prog.clone();
        let usages = remove_dead_code(&mut prog);
        let expected_usages = HashMap::from([
            (id!("main"), Usage::Multiple),
            (id!("a"), Usage::Multiple),
            (id!("b"), Usage::Once),
        ]);
        assert_eq!(usages, expected_usages);
        assert_eq!(prog, expected);
    }

    #[test]
    fn dead_bindings_over_branches() {
        #[rustfmt::skip]
        let main = def!(id!("main"), [],
            lit!(41, id!("dead", 0),
            lit!(0, id!("default", 1),
            lit!(42, id!("alive", 2),
            create!(id!("unused", 3), ty!(id!("Dead")), [
                clause!(id!("use", 4), [], exit!(id!("dead", 0)))
            ],
            letin!(id!("dead_xtor", 5), id!("A"), [bind!(id!("dead", 0))],
            letin!(id!("scrut", 6), id!("B"), [],
            switch!(id!("scrut", 6), [
                clause!(id!("A", 7), [bind!(id!("a", 8))], exit!(id!("a", 8))),
                clause!(id!("B", 9), [], exit!(id!("alive", 2))),
                clause!(id!("C", 10), [], exit!(id!("default", 1)))
            ]))))))));
        let mut prog = prog!([main]);
        remove_dead_bindings(&mut prog);
        #[rustfmt::skip]
        let expected = prog!([def!(id!("main"), [],
            lit!(0, id!("default", 1),
            lit!(42, id!("alive", 2),
            letin!(id!("scrut", 6), id!("B"), [],
            switch!(id!("scrut", 6), [
                clause!(id!("A", 7), [bind!(id!("a", 8))], exit!(id!("a", 8))),
                clause!(id!("B", 9), [], exit!(id!("alive", 2))),
                clause!(id!("C", 10), [], exit!(id!("default", 1)))
            ])))))]);
        assert_eq!(prog, expected);
    }

    #[test]
    fn dead_param_in_main_remains() {
        let main = || {
            def!(
                id!("main"),
                [bind!(id!("n", 1)), bind!(id!("m", 2))],
                exit!(id!("n", 1))
            )
        };
        let prog = || prog!([main()], [], 2);
        let mut actual = prog();
        remove_dead_code(&mut actual);
        let expected = prog();
        assert_eq!(actual, expected);
    }

    #[test]
    fn dead_param_mutual_rec() {
        #[rustfmt::skip]
        let main = def!(id!("main"), [],
            lit!(1, id!("a", 1),
            lit!(2, id!("b", 2),
            lit!(3, id!("c", 3),
            call!(id!("f"), [bind!(id!("a", 1)), bind!(id!("b", 2)), bind!(id!("c", 3))]))))
        );
        #[rustfmt::skip]
        let f = def!(id!("f"), [bind!(id!("a", 4)), bind!(id!("b", 5)), bind!(id!("c", 6))],
            call!(id!("g"), [bind!(id!("a", 4)), bind!(id!("c", 6))])
        );
        #[rustfmt::skip]
        let g = def!(id!("g"), [bind!(id!("a", 7)), bind!(id!("b", 8))],
            lit!(0, id!("c", 9),
            call!(id!("f"), [bind!(id!("a", 7)), bind!(id!("b", 8)), bind!(id!("c", 9))]))
        );

        let mut prog = prog!([main, f, g]);
        remove_dead_code(&mut prog);

        #[rustfmt::skip]
        let expected_main = def!(id!("main"), [],
            lit!(1, id!("a", 1),
            call!(id!("f"), [bind!(id!("a", 1))]))
        );
        #[rustfmt::skip]
        let expected_f = def!(id!("f"), [bind!(id!("a", 4))],
            call!(id!("g"), [bind!(id!("a", 4))])
        );
        let expected_g = def!(
            id!("g"),
            [bind!(id!("a", 7))],
            call!(id!("f"), [bind!(id!("a", 7))])
        );
        let expected = prog!([expected_main, expected_f, expected_g]);
        assert_eq_defs(&prog.defs, &expected.defs);
    }
}

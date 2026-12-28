use std::collections::{HashMap, HashSet};

use axcut::syntax::{Identifier, Prog};
use replace_with::replace_with_or_abort;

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

// TODO: Remove dead parameters (also at call-sites!)
pub fn remove_dead_bindings(prog: &mut Prog) {
    for def in prog.defs.iter_mut() {
        let mut free = HashSet::new();
        replace_with_or_abort(&mut def.body, |body| {
            body.remove_dead_bindings(&mut free)
        });
    }
}

pub fn remove_dead_code(prog: &mut Prog) -> HashMap<Identifier, Usage> {
    let usages = function_usages(prog);
    remove_dead_functions(prog, &usages);
    remove_dead_bindings(prog);
    usages
}

#[cfg(test)]
mod tests {
    use super::*;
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
}

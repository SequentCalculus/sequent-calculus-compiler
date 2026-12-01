use std::collections::{HashMap, HashSet};

use axcut::syntax::{Def, Identifier, Prog};
use replace_with::replace_with_or_abort;

use super::{dead_bindings::DeadBindings, label_occurences::LabelOccurrences};

pub fn dead_code(prog: &mut Prog) {
    prog.use_defs(|defs| {
        let indices: HashMap<Identifier, usize> = defs
            .iter()
            .enumerate()
            .map(|(i, d)| (d.name.clone(), i))
            .collect();
        let mut used_indices = HashSet::from([0]);
        let entry = &defs[0];
        entry
            .body
            .label_occurrences(&defs, &indices, &mut used_indices);

        let mut used_defs: Vec<Def> = defs
            .into_iter()
            .enumerate()
            .filter_map(|(i, d)| {
                if used_indices.contains(&i) {
                    Some(d)
                } else {
                    None
                }
            })
            .collect();

        for def in used_defs.iter_mut() {
            replace_with_or_abort(&mut def.body, |body| {
                body.dead_bindings(&mut HashSet::new())
            });
        }

        used_defs
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use axcut_macros::{bind, call, clause, create, def, exit, id, letin, lit, prog, switch, ty};

    #[test]
    fn unused_transitive() {
        let main = def!(id!("main"), [],
            lit!(3, id!("x"),
            exit!(id!("x"))));
        let unused = def!(id!("u"), [bind!(id!("y"))],
            call!(id!("ubu"), [bind!(id!("y"))]));
        let used_by_unused = def!(id!("ubu"), [bind!(id!("z"))],
            call!(id!("u"), [bind!(id!("z"))]));
        let mut prog = prog!([main.clone(), unused, used_by_unused]);
        dead_code(&mut prog);

        let expected = prog!([main]);
        assert_eq!(prog, expected);
    }

    #[test]
    fn mutual_rec() {
        let main = def!(id!("main"), [],
            call!(id!("a"), []));
        let a = def!(id!("a"), [],
            call!(id!("b"), []));
        let b = def!(id!("b"), [],
            call!(id!("a"), []));
        
        let mut prog = prog!([main.clone(), a, b]);
        let expected = prog.clone();
        dead_code(&mut prog);
        assert_eq!(prog, expected);
    }

    #[test]
    fn dead_bindings_over_branches() {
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
        dead_code(&mut prog);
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
use crate::eliminate::{
    Eliminate, EliminateState, expand_call_sites::expand_definitions, flow::flow, lift::Lifter,
};
use axcut::syntax::{Identifier, Prog};
use replace_with::replace_with_or_abort;
use std::collections::{HashMap, HashSet};

pub fn eliminate(prog: &mut Prog) -> HashSet<Identifier> {
    prog.use_defs_and_max_id(|mut defs, max_id| {
        let mut lifter = Lifter {
            global_switches: HashMap::new(),
            max_id: max_id,
            join_points: HashSet::new(),
        };
        lifter.lift_global_switches(&mut defs);
        lifter.lift_creates(&mut defs);

        let flow = flow(&defs);

        let mut state = EliminateState { lifter, flow };

        for def in defs.iter_mut() {
            replace_with_or_abort(&mut def.body, |body| body.eliminate(&mut state));
        }

        expand_definitions(&mut defs, &mut state.lifter.max_id);

        (state.lifter.join_points, defs, state.lifter.max_id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::assert_alpha_eq;
    use axcut::syntax::{Def, Prog};
    use axcut_macros::{bind, call, clause, def, exit, id, letin, lit, prd, prog, switch, ty};

    fn assert_eliminated(mut prog: Prog, expected: &[Def]) {
        eliminate(&mut prog);
        assert_alpha_eq(&prog.defs, expected);
    }

    #[test]
    fn eliminates_switch_on_known_constructor() {
        let t = || ty!(id!("T"));
        let n = || bind!(id!("n", 1));

        #[rustfmt::skip]
        let main = def!(id!("main"), [n()],
            letin!(id!("w", 2), t(), id!("B"), [n()],
            switch!(id!("w", 2), t(), [
                clause!(id!("A"), [], lit!(0, id!("z", 3), exit!(id!("z", 3)))),
                clause!(id!("B"), [bind!(id!("m", 4))], exit!(id!("m", 4)))
            ]))
        );
        #[rustfmt::skip]
        let expected = def!(id!("main"), [n()],
            letin!(id!("w", 2), t(), id!("B"), [n()],
            exit!(id!("n", 1)))
        );

        assert_eliminated(prog!([main], [], 4), &[expected]);
    }

    #[test]
    fn eliminates_known_switch_out_of_scope() {
        let n = || id!("n", 1);
        let x = || id!("x", 2);
        let t = || ty!(id!("T"));
        let bind_x = |ident: Identifier| bind!(ident, prd!(), t());
        #[rustfmt::skip]
        let main = def!(id!("main"), [],
            lit!(42, n(),
            letin!(x(), t(), id!("X", 3), [bind!(n())],
            call!(id!("f"), [bind_x(x())])))
        );
        let f = def!(
            id!("f"),
            [bind_x(id!("x", 4))],
            call!(id!("g"), [bind_x(id!("x", 4))])
        );
        #[rustfmt::skip]
        let g = def!(id!("g"), [bind_x(id!("x", 5))],
            lit!(-1, id!("no_global_switch", 7),
            switch!(id!("x", 5), [
                clause!(id!("X", 3), [bind!(id!("n", 6))], exit!(id!("n", 6)))
            ]))
        );
        let prog = prog!([main, f, g], [], 6);

        #[rustfmt::skip]
        let expected_main = def!(id!("main"), [],
            lit!(42, n(),
            letin!(x(), t(), id!("X", 3), [bind!(n())],
            call!(id!("f"), [bind_x(x()), bind!(n())])))
        );
        let expected_f = def!(
            id!("f"),
            [bind_x(id!("x", 4)), bind!(id!("n", 7))],
            call!(id!("g"), [bind_x(id!("x", 4)), bind!(id!("n", 7))])
        );
        #[rustfmt::skip]
        let expected_g = def!(
            id!("g"),
            [bind_x(id!("x", 5)), bind!(id!("n", 6))],
            lit!(-1, id!("no_global_switch", 7),
            exit!(id!("n", 6)))
        );
        assert_eliminated(prog, &[expected_main, expected_f, expected_g]);
    }
}

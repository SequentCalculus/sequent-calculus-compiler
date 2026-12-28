use crate::{
    dead_code::program::{function_usages, remove_dead_functions},
    eliminate::{
        Eliminate, EliminateState, expand_call_sites::expand_definitions, flow::flow, lift::Lifter,
    },
};
use axcut::{
    syntax::{Identifier, Prog},
    traits::substitution::Subst,
};
use replace_with::replace_with_or_abort;
use std::collections::{HashMap, HashSet};

pub fn eliminate(prog: &mut Prog) -> HashSet<Identifier> {
    // makes the flow accurate and complete
    let usages = function_usages(prog);
    remove_dead_functions(prog, &usages);
    prog.use_defs_and_max_id(|mut defs, max_id| {
        let mut lifter = Lifter {
            global_switches: HashMap::new(),
            max_id: max_id,
            join_points: HashSet::new(),
        };
        lifter.lift_global_switches(&mut defs);
        lifter.lift_creates(&mut defs);

        let flow = flow(&defs);

        let mut state = EliminateState {
            lifter,
            flow,
            renamed_binders: HashMap::new(),
        };

        for def in defs.iter_mut() {
            replace_with_or_abort(&mut def.body, |body| body.eliminate(&mut state));
        }

        let renaming = state.renaming();
        for def in defs.iter_mut() {
            replace_with_or_abort(&mut def.body, |body| body.subst_sim(&renaming));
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
    fn known_constructor() {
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
    fn known_switch_out_of_scope() {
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

    #[test]
    fn dead_code_cycle() {
        let x = || id!("x", 2);
        let main = def!(id!("main"), [], lit!(0, id!("n", 1), exit!(id!("n", 1))));
        #[rustfmt::skip]
        let dead = def!(id!("dead"), [bind!(x())],
            call!(id!("dead"), [bind!(x())])
        );

        assert_eliminated(prog!([main.clone(), dead], [], 2), &[main]);
    }

    #[test]
    fn tolerate_stale_flow() {
        let t = || ty!(id!("T"));
        let bind_t = |ident: Identifier| bind!(ident, prd!(), t());
        let n = || id!("n", 1);
        let w = || id!("w", 2);
        let m = || id!("m", 3);
        let v = || id!("v", 4);
        let o = || id!("o", 5);
        let p = || id!("p", 6);
        let z = || id!("z", 7);
        #[rustfmt::skip]
        let main = def!(id!("main"), [],
            lit!(1, n(),
            letin!(w(), t(), id!("Box"), [bind!(n())],
            switch!(w(), t(), [
                // eliminating this switch replaces m with n
                clause!(id!("Box"), [bind!(m())],
                    // the flow recorded v -> Box(m), which is now stale
                    letin!(v(), t(), id!("Box"), [bind!(m())],
                    call!(id!("g"), [bind_t(v())])))
            ])))
        );
        #[rustfmt::skip]
        let g = def!(id!("g"), [bind_t(p())],
            lit!(0, z(), // not a global switch
            switch!(p(), t(), [
                clause!(id!("Box"), [bind!(o())], exit!(o()))
            ]))
        );

        #[rustfmt::skip]
        let expected_main = def!(id!("main"), [],
            lit!(1, n(),
            letin!(w(), t(), id!("Box"), [bind!(n())],
            letin!(v(), t(), id!("Box"), [bind!(n())],
            call!(id!("g"), [bind_t(v()), bind!(n())]))))
        );
        #[rustfmt::skip]
        let expected_g = def!(id!("g"), [bind_t(p()), bind!(id!("n", 8))],
            lit!(0, z(),
            exit!(id!("n", 8)))
        );
        assert_eliminated(prog!([main, g], [], 7), &[expected_main, expected_g]);
    }
}

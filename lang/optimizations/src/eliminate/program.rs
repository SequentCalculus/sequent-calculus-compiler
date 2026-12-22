use crate::eliminate::{Eliminate, EliminateState, flow::flow, lift::Lifter};
use axcut::syntax::{Identifier, Prog};
use replace_with::replace_with_or_abort;
use std::collections::{HashMap, HashSet};

pub fn eliminate(prog: &mut Prog) -> HashSet<Identifier> {
    prog.use_defs_and_max_id(|mut defs, max_id| {
        let mut lifter = Lifter {
            global_switches: HashMap::new(),
            max_id,
            join_points: HashSet::new(),
        };
        lifter.lift_global_switches(&mut defs);
        lifter.lift_creates(&mut defs);

        let flow = flow(&defs);

        let mut state = EliminateState {
            lifter,
            flow,
            scope: HashSet::new(),
        };

        for def in defs.iter_mut() {
            state.scope = def.context.iter_ids().collect();
            replace_with_or_abort(&mut def.body, |body| body.eliminate(&mut state));
        }

        (state.lifter.join_points, defs, state.lifter.max_id)
    })
}

// TODO: Add flow tests
#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::assert_alpha_eq;
    use axcut::syntax::{Def, Prog};
    use axcut_macros::{bind, clause, def, exit, id, letin, lit, prog, switch, ty};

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
}

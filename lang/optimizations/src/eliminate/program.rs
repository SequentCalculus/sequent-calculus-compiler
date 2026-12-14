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

// TODO: Rewrite tests/move lifting tests into lift.rs
#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::assert_alpha_eq;
    use axcut::syntax::{Def, Prog};
    use axcut_macros::{
        bind, call, clause, cns, create, def, exit, id, invoke, letin, lit, prd, prog, sum, switch,
        ty,
    };

    fn lifted_names(prog: &Prog, num_original: usize) -> HashSet<Identifier> {
        prog.defs[num_original..]
            .iter()
            .map(|def| def.name.clone())
            .collect()
    }

    fn assert_eliminated(mut prog: Prog, expected: &[Def]) {
        let num_original = prog.defs.len();
        let join_points = eliminate(&mut prog);
        assert_alpha_eq(&prog.defs, expected);
        assert_eq!(join_points, lifted_names(&prog, num_original));
    }

    #[test]
    fn lifts_global_switch() {
        let t = || ty!(id!("T"));
        let k = || ty!(id!("K"));
        let f = def!(
            id!("f"),
            [
                bind!(id!("x", 1), prd!(), t()),
                bind!(id!("n", 2)),
                bind!(id!("k", 3), cns!(), k())
            ],
            switch!(
                id!("x", 1),
                t(),
                [
                    // lifted
                    clause!(
                        id!("A"),
                        [],
                        lit!(
                            1,
                            id!("y", 4),
                            sum!(id!("y", 4), id!("n", 2), id!("r", 5), exit!(id!("r", 5)))
                        )
                    ),
                    // not lifted
                    clause!(id!("B"), [], exit!(id!("n", 2))),
                    clause!(
                        id!("C"),
                        [],
                        invoke!(id!("k", 3), id!("Ret"), k(), [bind!(id!("n", 2))])
                    ),
                    clause!(
                        id!("D"),
                        [],
                        call!(
                            id!("f"),
                            [
                                bind!(id!("x", 1), prd!(), t()),
                                bind!(id!("n", 2)),
                                bind!(id!("k", 3), cns!(), k())
                            ]
                        )
                    ),
                    // lifted, and its switch is lifted recursively
                    clause!(
                        id!("E"),
                        [bind!(id!("m", 6), prd!(), t())],
                        switch!(
                            id!("m", 6),
                            t(),
                            [
                                clause!(id!("A"), [], lit!(2, id!("y", 7), exit!(id!("y", 7)))),
                                clause!(id!("B"), [], exit!(id!("n", 2)))
                            ]
                        )
                    )
                ]
            )
        );
        let prog = prog!([f], [], 7);

        let lifted_a = id!("lifted_clause", 100);
        let lifted_e = id!("lifted_clause", 101);
        let lifted_e_a = id!("lifted_clause", 102);
        let expected = [
            def!(
                id!("f"),
                [
                    bind!(id!("x", 1), prd!(), t()),
                    bind!(id!("n", 2)),
                    bind!(id!("k", 3), cns!(), k())
                ],
                switch!(
                    id!("x", 1),
                    t(),
                    [
                        clause!(id!("A"), [], call!(lifted_a.clone(), [bind!(id!("n", 2))])),
                        clause!(id!("B"), [], exit!(id!("n", 2))),
                        clause!(
                            id!("C"),
                            [],
                            invoke!(id!("k", 3), id!("Ret"), k(), [bind!(id!("n", 2))])
                        ),
                        clause!(
                            id!("D"),
                            [],
                            call!(
                                id!("f"),
                                [
                                    bind!(id!("x", 1), prd!(), t()),
                                    bind!(id!("n", 2)),
                                    bind!(id!("k", 3), cns!(), k())
                                ]
                            )
                        ),
                        clause!(
                            id!("E"),
                            [bind!(id!("m", 6), prd!(), t())],
                            call!(
                                lifted_e.clone(),
                                [bind!(id!("m", 6), prd!(), t()), bind!(id!("n", 2))]
                            )
                        )
                    ]
                )
            ),
            def!(
                lifted_a,
                [bind!(id!("n", 10))],
                lit!(
                    1,
                    id!("y", 11),
                    sum!(
                        id!("y", 11),
                        id!("n", 10),
                        id!("r", 12),
                        exit!(id!("r", 12))
                    )
                )
            ),
            def!(
                lifted_e_a.clone(),
                [],
                lit!(2, id!("y", 13), exit!(id!("y", 13)))
            ),
            def!(
                lifted_e,
                [bind!(id!("m", 14), prd!(), t()), bind!(id!("n", 15))],
                switch!(
                    id!("m", 14),
                    t(),
                    [
                        clause!(id!("A"), [], call!(lifted_e_a, [])),
                        clause!(id!("B"), [], exit!(id!("n", 15)))
                    ]
                )
            ),
        ];
        assert_eliminated(prog, &expected);
    }

    #[test]
    fn eliminates_switch_on_known_constructor() {
        let t = || ty!(id!("T"));
        let main = def!(
            id!("main"),
            [],
            lit!(
                5,
                id!("n", 1),
                letin!(
                    id!("w", 2),
                    t(),
                    id!("B"),
                    [bind!(id!("n", 1))],
                    switch!(
                        id!("w", 2),
                        t(),
                        [
                            clause!(id!("A"), [], lit!(0, id!("z", 3), exit!(id!("z", 3)))),
                            clause!(id!("B"), [bind!(id!("m", 4))], exit!(id!("m", 4)))
                        ]
                    )
                )
            )
        );
        let prog = prog!([main], [], 4);
        let expected = [def!(
            id!("main"),
            [],
            lit!(
                5,
                id!("n", 1),
                letin!(
                    id!("w", 2),
                    t(),
                    id!("B"),
                    [bind!(id!("n", 1))],
                    exit!(id!("n", 1))
                )
            )
        )];
        assert_eliminated(prog, &expected);
    }

    #[test]
    fn lifts_create_clauses_and_eliminates_invoke() {
        let k = || ty!(id!("K"));
        let main = def!(
            id!("main"),
            [],
            lit!(
                3,
                id!("a", 1),
                create!(
                    id!("k", 2),
                    k(),
                    [
                        // lifted
                        clause!(
                            id!("Ret"),
                            [bind!(id!("r", 3))],
                            lit!(
                                2,
                                id!("y", 4),
                                sum!(id!("r", 3), id!("y", 4), id!("z", 5), exit!(id!("z", 5)))
                            )
                        ),
                        // not lifted
                        clause!(id!("Done"), [], exit!(id!("a", 1)))
                    ],
                    invoke!(id!("k", 2), id!("Ret"), k(), [bind!(id!("a", 1))])
                )
            )
        );
        let prog = prog!([main], [], 5);

        let lifted = id!("lifted_clause", 100);
        let expected = [
            def!(
                id!("main"),
                [],
                lit!(
                    3,
                    id!("a", 1),
                    create!(
                        id!("k", 2),
                        k(),
                        [
                            clause!(
                                id!("Ret"),
                                [bind!(id!("r", 3))],
                                call!(lifted.clone(), [bind!(id!("r", 3))])
                            ),
                            clause!(id!("Done"), [], exit!(id!("a", 1)))
                        ],
                        call!(lifted.clone(), [bind!(id!("a", 1))])
                    )
                )
            ),
            def!(
                lifted,
                [bind!(id!("r", 10))],
                lit!(
                    2,
                    id!("y", 11),
                    sum!(
                        id!("r", 10),
                        id!("y", 11),
                        id!("z", 12),
                        exit!(id!("z", 12))
                    )
                )
            ),
        ];
        assert_eliminated(prog, &expected);
    }

    #[test]
    fn keeps_switch_when_xtor_args_are_out_of_scope() {
        let t = || ty!(id!("T"));
        let main = def!(
            id!("main"),
            [],
            lit!(
                5,
                id!("n", 1),
                letin!(
                    id!("x", 2),
                    t(),
                    id!("B"),
                    [bind!(id!("n", 1))],
                    call!(id!("f"), [bind!(id!("x", 2), prd!(), t())])
                )
            )
        );
        let f = def!(
            id!("f"),
            [bind!(id!("y", 3), prd!(), t())],
            switch!(
                id!("y", 3),
                t(),
                [clause!(id!("B"), [bind!(id!("m", 4))], exit!(id!("m", 4)))]
            )
        );
        let prog = prog!([main, f.clone()], [], 4);

        let expected = [
            def!(
                id!("main"),
                [],
                lit!(
                    5,
                    id!("n", 1),
                    letin!(
                        id!("x", 2),
                        t(),
                        id!("B"),
                        [bind!(id!("n", 1))],
                        exit!(id!("n", 1))
                    )
                )
            ),
            // `y` is known to be `B(n)`, but `n` is not in scope in `f`
            f,
        ];
        assert_eliminated(prog, &expected);
    }

    #[test]
    fn keeps_invoke_on_passed_closure_with_out_of_scope_free_vars() {
        let k = || ty!(id!("K"));
        let main = def!(
            id!("main"),
            [],
            lit!(
                3,
                id!("a", 1),
                create!(
                    id!("k", 2),
                    k(),
                    [clause!(
                        id!("Ret"),
                        [bind!(id!("r", 3))],
                        call!(id!("h"), [bind!(id!("a", 1)), bind!(id!("r", 3))])
                    )],
                    call!(id!("g"), [bind!(id!("k", 2), cns!(), k())])
                )
            )
        );
        let g = def!(
            id!("g"),
            [bind!(id!("j", 4), cns!(), k())],
            lit!(
                1,
                id!("b", 5),
                invoke!(id!("j", 4), id!("Ret"), k(), [bind!(id!("b", 5))])
            )
        );
        let h = def!(
            id!("h"),
            [bind!(id!("x", 6)), bind!(id!("y", 7))],
            exit!(id!("y", 7))
        );
        let prog = prog!([main.clone(), g.clone(), h.clone()], [], 7);

        // The clause mentions `a`, which is not in scope in `g`
        let expected = [main, g, h];
        assert_eliminated(prog, &expected);
    }
}

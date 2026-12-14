use axcut::syntax::{Def, Identifier, Prog};
use replace_with::replace_with_or_abort;
use std::collections::{HashMap, HashSet};

use crate::{dead_code::Usage, inline::statements::InlineUsedOnce};

use super::{
    AllowedGrowth, def,
    length::{DefWithLen, Length},
};

pub fn inline_used_once(prog: &mut Prog, usages: HashMap<Identifier, Usage>) {
    prog.use_defs(|defs| {
        let (to_inline, mut inline_into): (Vec<Def>, Vec<Def>) = defs
            .into_iter()
            .partition(|d| usages.get(&d.name).is_some_and(|u| *u == Usage::Once));
        let mut to_inline: HashMap<Identifier, Def> =
            to_inline.into_iter().map(|d| (d.name.clone(), d)).collect();

        for def in inline_into.iter_mut() {
            replace_with_or_abort(&mut def.body, |body| body.inline_used_once(&mut to_inline));
        }
        inline_into
    });
}

pub fn inline(
    prog: &mut Prog,
    usages: HashMap<Identifier, Usage>,
    dont_inline: &HashSet<Identifier>,
    max_size: impl Fn(&Def) -> i32,
) {
    inline_used_once(prog, usages);
    inline_bfs(prog, dont_inline, max_size);
}

pub const DEFAULT_INLINE_GROWTH_FACTOR: i32 = 5;
pub const DEFAULT_MIN_INLINE_GROWTH: i32 = 0;

pub fn default_max_inline_size(def: &Def) -> i32 {
    relative_max_inline_size(def, DEFAULT_INLINE_GROWTH_FACTOR, DEFAULT_MIN_INLINE_GROWTH)
}

pub fn relative_max_inline_size(def: &Def, factor: i32, min_growth: i32) -> i32 {
    let len = def.body.len();
    (factor * len).max(len + min_growth)
}

/// Inlines calls in BFS order into every definition not in `dont_inline`, as long as the length
/// of the definition's body does not exceed `max_size(def)`.
pub fn inline_bfs(
    prog: &mut Prog,
    dont_inline: &HashSet<Identifier>,
    max_size: impl Fn(&Def) -> i32,
) {
    prog.use_defs_and_max_id(|mut defs, mut max_id| {
        let mut def_map: HashMap<Identifier, DefWithLen> = HashMap::with_capacity(defs.len());
        for (i, def) in defs.iter().enumerate() {
            let len = def.body.len();
            def_map.insert(def.name.clone(), DefWithLen { index: i, len });
        }

        let original_defs = defs.clone();
        for def in defs.iter_mut() {
            if !dont_inline.contains(&def.name) {
                let len = def_map[&def.name].len;
                let max_size = max_size(def);
                if len <= max_size {
                    let allowed_growth = AllowedGrowth::new(max_size - len);
                    def::inline_bfs(def, &original_defs, &def_map, &mut max_id, allowed_growth);
                }
            }
        }

        ((), defs, max_id)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dead_code::program::function_usages, test_utils::assert_alpha_eq};
    use axcut_macros::{bind, call, def, exit, id, ife, lit, prog, sub};

    #[test]
    fn used_once_inlines_exactly_used_once() {
        let main = def!(
            id!("main"),
            [bind!(id!("x", 1))],
            ife!(
                id!("x", 1),
                call!(id!("a"), [bind!(id!("x", 1))]),
                call!(id!("twice"), [bind!(id!("x", 1))])
            )
        );
        let a = def!(
            id!("a"),
            [bind!(id!("y", 2))],
            lit!(1, id!("z", 3), call!(id!("b"), [bind!(id!("z", 3))]))
        );
        let b = def!(
            id!("b"),
            [bind!(id!("v", 4))],
            call!(id!("twice"), [bind!(id!("v", 4))])
        );
        let twice = def!(id!("twice"), [bind!(id!("w", 5))], exit!(id!("w", 5)));
        let mut prog = prog!([main, a, b, twice.clone()]);

        let usages = function_usages(&prog);
        let expected_usages = HashMap::from([
            (id!("main"), Usage::Multiple),
            (id!("a"), Usage::Once),
            (id!("b"), Usage::Once),
            (id!("twice"), Usage::Multiple),
        ]);
        assert_eq!(usages, expected_usages);

        inline_used_once(&mut prog, usages);

        let expected_main = def!(
            id!("main"),
            [bind!(id!("x", 1))],
            ife!(
                id!("x", 1),
                lit!(1, id!("z", 3), call!(id!("twice"), [bind!(id!("z", 3))])),
                call!(id!("twice"), [bind!(id!("x", 1))])
            )
        );
        let expected_prog = prog!([expected_main, twice]);
        assert_eq!(prog, expected_prog);
    }

    fn branching_prog() -> Prog {
        let main = def!(
            id!("main"),
            [bind!(id!("x", 1))],
            ife!(
                id!("x", 1),
                call!(id!("l"), [bind!(id!("x", 1))]),
                call!(id!("r"), [bind!(id!("x", 1))])
            )
        );
        assert_eq!(main.body.len(), 3);

        let l = def!(
            id!("l"),
            [bind!(id!("x", 2))],
            lit!(1, id!("y", 6), call!(id!("l2"), [bind!(id!("x", 2))]))
        );
        assert_eq!(l.body.len(), 2);

        let l2 = def!(
            id!("l2"),
            [bind!(id!("x", 3))],
            lit!(2, id!("z", 7), exit!(id!("z", 7)))
        );
        assert_eq!(l2.body.len(), 2);

        let r = def!(
            id!("r"),
            [bind!(id!("x", 4))],
            lit!(3, id!("y", 8), call!(id!("r2"), [bind!(id!("x", 4))]))
        );
        assert_eq!(r.body.len(), 2);

        let r2 = def!(
            id!("r2"),
            [bind!(id!("x", 5))],
            lit!(4, id!("z", 9), exit!(id!("z", 9)))
        );
        assert_eq!(r2.body.len(), 2);

        prog!([main, l, l2, r, r2], [], 9)
    }

    #[test]
    fn bfs_treats_branches_fairly() {
        let x = || id!("x", 1);
        let inlined_l = || lit!(1, id!("y", 10), call!(id!("l2"), [bind!(x())]));
        let inlined_r = || lit!(3, id!("y", 11), call!(id!("r2"), [bind!(x())]));
        let inlined_l2 = || lit!(2, id!("z", 12), exit!(id!("z", 12)));
        let inlined_r2 = || lit!(4, id!("z", 13), exit!(id!("z", 13)));
        let cases = [
            // budget for one inlining: only the first branch at depth 1
            (1, ife!(x(), inlined_l(), call!(id!("r"), [bind!(x())]))),
            // budget for two inlinings: both branches at depth 1, none at depth 2
            (2, ife!(x(), inlined_l(), inlined_r())),
            // budget for three inlinings: depth 2 of the first branch
            (
                3,
                ife!(x(), lit!(1, id!("y", 10), inlined_l2()), inlined_r()),
            ),
            // budget for everything
            (
                4,
                ife!(
                    x(),
                    lit!(1, id!("y", 10), inlined_l2()),
                    lit!(3, id!("y", 11), inlined_r2())
                ),
            ),
        ];
        for (min_growth, expected_body) in cases {
            let mut prog = branching_prog();
            inline_bfs(&mut prog, &HashSet::new(), |def| {
                relative_max_inline_size(def, 1, min_growth)
            });
            let expected_main = def!(id!("main"), [bind!(x())], expected_body);
            assert_alpha_eq(&prog.defs[..1], &[expected_main]);
        }
    }

    #[test]
    fn bfs_respects_limit() {
        let main = def!(
            id!("main"),
            [bind!(id!("n", 1))],
            call!(id!("f"), [bind!(id!("n", 1))])
        );

        let f = def!(
            id!("f"),
            [bind!(id!("n", 2))],
            ife!(
                id!("n", 2),
                exit!(id!("n", 2)),
                lit!(
                    1,
                    id!("one", 3),
                    sub!(
                        id!("n", 2),
                        id!("one", 3),
                        id!("m", 4),
                        call!(id!("f"), [bind!(id!("m", 4))])
                    )
                )
            )
        );
        let original = prog!([main, f]);
        for factor in 1..40 {
            let mut prog = original.clone();
            inline_bfs(&mut prog, &HashSet::new(), |def| {
                relative_max_inline_size(def, factor, 0)
            });
            for (def, original_def) in prog.defs.iter().zip(&original.defs) {
                assert!(def.body.len() <= factor * original_def.body.len());
            }
            // main has length 1, so its limit is `factor`, and every inlining of `f` replaces a
            // call by a body of length 5, so it grows main by 4
            let expected_len = 1 + 4 * ((factor - 1) / 4);
            assert_eq!(prog.defs[0].body.len(), expected_len, "factor {factor}");
        }
    }

    /// main -> a -> b -> c, where the bodies of `a` and `b` are just calls (which permute the
    /// arguments) and `c` is the first definition with a non-call body.
    fn chain_prog() -> Prog {
        let main = def!(
            id!("main"),
            [bind!(id!("x", 1)), bind!(id!("y", 2))],
            call!(id!("a"), [bind!(id!("x", 1)), bind!(id!("y", 2))])
        );
        let a = def!(
            id!("a"),
            [bind!(id!("p", 3)), bind!(id!("q", 4))],
            call!(id!("b"), [bind!(id!("q", 4)), bind!(id!("p", 3))])
        );
        let b = def!(
            id!("b"),
            [bind!(id!("u", 5)), bind!(id!("v", 6))],
            call!(id!("c"), [bind!(id!("u", 5)), bind!(id!("v", 6))])
        );
        let c = def!(
            id!("c"),
            [bind!(id!("s", 7)), bind!(id!("t", 8))],
            sub!(id!("s", 7), id!("t", 8), id!("r", 9), exit!(id!("r", 9)))
        );
        assert_eq!(c.body.len(), 2);
        prog!([main, a, b, c], [], 9)
    }

    #[test]
    fn bfs_follows_call_chain() {
        let x = || id!("x", 1);
        let y = || id!("y", 2);
        let cases: [(i32, axcut::syntax::Statement); 2] = [
            // no budget to inline `c`, but the chain is still shortcut to a direct call of `c`
            (1, call!(id!("c"), [bind!(y()), bind!(x())]).into()),
            // `a` and `b` cost nothing, so the budget for one growth suffices to inline `c`
            (2, sub!(y(), x(), id!("r", 10), exit!(id!("r", 10))).into()),
        ];
        for (factor, expected_body) in cases {
            let mut prog = chain_prog();
            inline_bfs(&mut prog, &HashSet::new(), |def| {
                relative_max_inline_size(def, factor, 0)
            });
            let expected_main = def!(id!("main"), [bind!(x()), bind!(y())], expected_body);
            assert_alpha_eq(&prog.defs[..1], &[expected_main]);
        }
    }

    #[test]
    fn bfs_terminates_on_self_cycle() {
        let main = def!(
            id!("main"),
            [bind!(id!("x", 1))],
            call!(id!("f"), [bind!(id!("x", 1))])
        );
        let f = def!(
            id!("f"),
            [bind!(id!("y", 2))],
            call!(id!("f"), [bind!(id!("y", 2))])
        );
        let mut prog = prog!([main.clone(), f.clone()], [], 2);
        inline_bfs(&mut prog, &HashSet::new(), |def| {
            relative_max_inline_size(def, 100, 0)
        });
        assert_alpha_eq(&prog.defs, &[main, f]);
    }

    #[test]
    fn bfs_terminates_on_cycle() {
        // main -> f -> g -> f -> ...
        let main = def!(
            id!("main"),
            [bind!(id!("x", 1))],
            call!(id!("f"), [bind!(id!("x", 1))])
        );
        let f = def!(
            id!("f"),
            [bind!(id!("y", 2))],
            call!(id!("g"), [bind!(id!("y", 2))])
        );
        let g = def!(
            id!("g"),
            [bind!(id!("z", 3))],
            call!(id!("f"), [bind!(id!("z", 3))])
        );
        let mut prog = prog!([main.clone(), f.clone(), g.clone()], [], 3);
        inline_bfs(&mut prog, &HashSet::new(), |def| {
            relative_max_inline_size(def, 100, 0)
        });
        // the chain is followed until it closes the cycle (main -> f -> g), then the body of `g`
        // is inlined once, which leaves main calling `f` without inlining any further
        assert_alpha_eq(&prog.defs, &[main, f, g]);
    }
}

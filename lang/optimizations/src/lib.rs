//! This crate contains optimization passes for axcut, namely inlining and cut elimination

use std::collections::{HashMap, HashSet};

use axcut::syntax::{Def, Identifier, Prog};

use crate::{
    dead_code::program::{function_usages, remove_dead_code},
    eliminate::program::eliminate,
    inline::program::{default_max_inline_size, inline, inline_bfs, inline_used_once},
};

mod dead_code;
mod eliminate;
mod inline;
mod call_graph;
mod uniquify_bound_vars;

#[cfg(test)]
mod test_utils;

pub const DEFAULT_NUM_PASSES: u64 = 10;
pub const DEFAULT_MAX_INLINE_BFS_SIZE: i32 = 100;

pub enum OptMode {
    Normal(u64),
    InlineOnly,
    EliminateOnly,
    DeadCodeOnly,
    None,
}

pub fn optimize(prog: &mut Prog, mode: &OptMode) {
    match mode {
        OptMode::Normal(passes) => {
            let mut dont_inline: HashSet<Identifier> = HashSet::new();
            let max_sizes: HashMap<Identifier, i32> = prog
                .defs
                .iter()
                .map(|def| (def.name.clone(), default_max_inline_size(def)))
                .collect();
            let max_size = |def: &Def| {
                max_sizes.get(&def.name).cloned().unwrap_or_else(|| {
                    panic!(
                        "Trying to inline into {:?} which was not originally in the program!",
                        def.name
                    )
                })
            };
            for _run in 0..*passes {
                let usages = remove_dead_code(prog);
                inline_used_once(prog, usages);
                inline_bfs(prog, &dont_inline, max_size);
                let join_points = eliminate(prog);
                dont_inline.extend(join_points);
            }
            let usages = remove_dead_code(prog);
            inline_used_once(prog, usages);
        }
        OptMode::EliminateOnly => {
            eliminate(prog);
        }
        OptMode::InlineOnly => {
            let usages = function_usages(prog);
            inline(prog, usages, &HashSet::new(), default_max_inline_size);
        }
        OptMode::DeadCodeOnly => {
            remove_dead_code(prog);
        }
        OptMode::None => {}
    }
}

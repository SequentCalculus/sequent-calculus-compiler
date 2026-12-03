//! This crate contains optimization passes for axcut, namely inlining and cut elimination

use std::collections::HashSet;

use axcut::syntax::{Identifier, Prog};

use crate::{
    dead_code::program::{dead_code, function_usages}, eliminate::program::eliminate, inline::program::{inline, inline_bfs, inline_used_once},
};

mod dead_code;
mod eliminate;
mod inline;

pub const DEFAULT_NUM_PASSES: u64 = 10;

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
            for _run in 0..*passes {
                let usages = dead_code(prog);
                inline_used_once(prog, usages);
                inline_bfs(prog, &dont_inline);
                let join_points = eliminate(prog);
                dont_inline.extend(join_points);
            }
            let usages = dead_code(prog);
            inline_used_once(prog, usages);
        }
        OptMode::EliminateOnly => { eliminate(prog); },
        OptMode::InlineOnly => {
            let usages = function_usages(prog);
            inline(prog, usages, &HashSet::new());
        }
        OptMode::DeadCodeOnly => { dead_code(prog); },
        OptMode::None => {}
    }
}

use axcut::syntax::{Def, Identifier, Prog};
use replace_with::replace_with_or_abort;
use std::collections::{HashMap, HashSet};

use crate::{dead_code::Usage, inline::statements::InlineUsedOnce};

use super::{
    def,
    AllowedGrowth,
    length::{DefWithLen, Length},
};

pub fn inline_used_once(prog: &mut Prog, usages: HashMap<Identifier, Usage>) {
    prog.use_defs(|defs| {
        let (to_inline, mut inline_into): (Vec<Def>, Vec<Def>) =
            defs.into_iter().partition(|d| usages.get(&d.name).is_some_and(|u| *u == Usage::Once));
        let mut to_inline: HashMap<Identifier, Def> =
            to_inline.into_iter().map(|d| (d.name.clone(), d)).collect();
        
        for def in inline_into.iter_mut() {
            replace_with_or_abort(&mut def.body, |body| body.inline_used_once(&mut to_inline));
        }
        inline_into
    });
}

pub fn inline(prog: &mut Prog, usages: HashMap<Identifier, Usage>, dont_inline: &HashSet<Identifier>) {
    inline_used_once(prog, usages);
    inline_bfs(prog, dont_inline);
}

pub fn inline_bfs(prog: &mut Prog, dont_inline: &HashSet<Identifier>) {
    prog.use_defs_and_max_id(|mut defs, mut max_id| {
        let mut def_map: HashMap<Identifier, DefWithLen> = HashMap::with_capacity(defs.len());
        for (i, def) in defs.iter().enumerate() {
            let len = def.body.len();
            def_map.insert(def.name.clone(), DefWithLen { index: i, len});
        }

        let original_defs = defs.clone();
        for def in defs.iter_mut() {
            let len = def_map[&def.name].len;
            let max_size = 100;
            if !dont_inline.contains(&def.name) && !(len > max_size) {
                let allowed_growth = AllowedGrowth::new(max_size - len);
                def::inline_bfs(def, &original_defs, &def_map, &mut max_id, allowed_growth);
            }
        }

        (defs, max_id)
    });   
}

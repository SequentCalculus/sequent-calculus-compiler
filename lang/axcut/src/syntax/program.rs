//! This module defines programs in AxCut.

use printer::{DocAllocator, Print};

use super::{Def, ID, TypeDeclaration};

/// This struct defines programs in AxCut. They consist of a list top-level functions and a list of
/// user-declared types. Moreover, it contains the highest [`ID`] currently used for
/// [`crate::syntax::Identifier`]s in the program.
#[derive(Debug, Clone, PartialEq)]
pub struct Prog {
    pub defs: Vec<Def>,
    pub types: Vec<TypeDeclaration>,
    pub max_id: ID,
}

impl Prog {
    /// This function applies the linearization procedure to the whole program, which means to all
    /// top-level functions.
    pub fn linearize(&mut self) {
        let new_defs = Vec::with_capacity(self.defs.len());
        for mut def in std::mem::replace(&mut self.defs, new_defs) {
            def = def.linearize(&mut self.max_id);
            self.defs.push(def);
        }
    }

    /// Calls `f` with the _owned_ definitions of the program.
    /// The result of `f` are the new definitons of the program.
    pub fn use_defs<F>(&mut self, f: F)
    where
        F: FnOnce(Vec<Def>) -> Vec<Def>,
    {
        let defs = std::mem::take(&mut self.defs);
        self.defs = f(defs);
    }

    /// Calls `f` with the _owned_ definitions (and max_id) of the program.
    /// The result of `f` are the new definitons (and max_id) of the program.
    pub fn use_defs_and_max_id<F, R>(&mut self, f: F) -> R
    where
        F: FnOnce(Vec<Def>, ID) -> (R, Vec<Def>, ID),
    {
        let defs = std::mem::take(&mut self.defs);
        let max_id = self.max_id;
        let res;
        (res, self.defs, self.max_id) = f(defs, max_id);
        res
    }
}

impl Print for Prog {
    fn print<'a>(
        &'a self,
        cfg: &printer::PrintCfg,
        alloc: &'a printer::Alloc<'a>,
    ) -> printer::Builder<'a> {
        // We usually separate declarations with an empty line, except when the `omit_decl_sep`
        // option is set. This is useful for typesetting examples in papers which have to make
        // economic use of vertical space.
        let sep = if cfg.omit_decl_sep {
            alloc.line()
        } else {
            alloc.line().append(alloc.line())
        };

        let types = self.types.iter().map(|typ| typ.print(cfg, alloc));
        let defs = self.defs.iter().map(|def| def.print(cfg, alloc));

        alloc
            .intersperse(types, alloc.line())
            .append(sep.clone())
            .append(alloc.intersperse(defs, sep))
    }
}

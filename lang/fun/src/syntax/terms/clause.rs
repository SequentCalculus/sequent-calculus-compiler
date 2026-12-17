//! This module defines a clause in a [match](crate::syntax::terms::Case) or a
//! [comatch](crate::syntax::terms::New) in Fun.

use derivative::Derivative;
use miette::SourceSpan;
use printer::tokens::{COMMA, FAT_ARROW};
use printer::*;

use crate::syntax::*;
use crate::traits::*;

use std::collections::HashSet;

/// This struct defines a clause in a match or a comatch in Fun. It consists of the
/// head of the clause, which is eiter a pattern or a copattern, of the context it
/// binds, and of the body.
///
/// Example:
/// ```text
/// Cons(x, xs) => 1 + len(xs)
/// ```
/// Matches the constructor `Cons` with arguments `x` and `xs` that can be used in the body.
#[derive(Derivative, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub struct Clause<H> {
    /// The source location
    #[derivative(PartialEq = "ignore")]
    pub span: SourceSpan,
    /// Head of the clause - either a pattern or copattern
    pub head: H,
    /// The typed bindings introduced by the entire clause head
    pub context: TypingContext,
    /// The expression evaluated when this clause is selected
    pub body: Term,
}

impl<H> OptTyped for Clause<H> {
    fn get_type(&self) -> Option<Ty> {
        self.body.get_type()
    }
}

impl<H: Print> Print for Clause<H> {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        let head = self.head.print(cfg, alloc);
        head.append(alloc.space())
            .append(FAT_ARROW)
            .align()
            .append(alloc.line())
            .append(self.body.print(cfg, alloc).group())
            .nest(cfg.indent)
    }
}

pub fn print_clauses<'a, H: Print>(
    clauses: &'a [Clause<H>],
    cfg: &PrintCfg,
    alloc: &'a Alloc<'a>,
) -> Builder<'a> {
    match clauses.len() {
        0 => alloc.space().braces_anno().group(),
        1 => alloc
            .line()
            .append(clauses[0].print(cfg, alloc).group())
            .nest(cfg.indent)
            .append(alloc.line())
            .braces_anno()
            .group(),
        _ => {
            let sep = alloc.text(COMMA).append(alloc.hardline());
            alloc
                .hardline()
                .append(
                    alloc.intersperse(
                        clauses
                            .iter()
                            .map(|clause| clause.print(cfg, alloc).group()),
                        sep,
                    ),
                )
                .nest(cfg.indent)
                .append(alloc.hardline())
                .braces_anno()
        }
    }
}

impl<H: UsedBinders> UsedBinders for Clause<H> {
    fn used_binders(&self, used: &mut HashSet<Var>) {
        self.head.used_binders(used);
        self.body.used_binders(used);
    }
}

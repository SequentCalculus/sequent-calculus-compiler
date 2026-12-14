//! Nested patterns for Fun match clauses an copattern arguments.
//!
//! Patterns describe binders, wildcards and recursive constructor structure.
//! Type annotations may be absent until type checking.
//! Destructor observation paths are represented separately.

use crate::syntax::*;
use crate::traits::*;
use printer::tokens::UNDERSCORE;
use printer::*;

use derivative::Derivative;
use miette::SourceSpan;
use std::collections::HashSet;

/// A recursive Fun pattern.
///
/// Constructor fields contain subpatterns rather than expression arguments.
/// Source locations do not affect structural equality.
#[derive(Derivative, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub enum Pattern {
    /// A variable or covariable binder with annotations stored in XVar.
    XVar(XVar),
    /// Accepts a position without introducing a binder.
    Wildcard {
        /// The source range of the entire pattern.
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        ty: Option<Ty>,
    },
    /// A constructor whose fields are described by nested patterns.
    Constructor {
        /// The source range of the entire pattern.
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        name: Name,
        /// Ordered patterns for the constructor fields.
        args: PatternVec,
        ty: Option<Ty>,
    },
}

/// The ordered pattern vector P used for constructor fields and destructor arguments.
pub type PatternVec = Vec<Pattern>;

impl OptTyped for Pattern {
    fn get_type(&self) -> Option<Ty> {
        match self {
            Pattern::XVar(xvar) => xvar.ty.clone(),
            Pattern::Wildcard { ty, .. } => ty.clone(),
            Pattern::Constructor { ty, .. } => ty.clone(),
        }
    }
}

impl UsedBinders for Pattern {
    fn used_binders(&self, used: &mut HashSet<Var>) {
        match self {
            Pattern::XVar(xvar) => {
                used.insert(xvar.var.clone());
            }
            Pattern::Wildcard { .. } => {}
            Pattern::Constructor { args, .. } => {
                args.used_binders(used);
            }
        }
    }
}

impl Print for Pattern {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        match self {
            Pattern::XVar(xvar) => xvar.print(cfg, alloc),
            Pattern::Wildcard { .. } => alloc.text(UNDERSCORE),
            Pattern::Constructor { name, args, .. } => {
                let args = if args.is_empty() {
                    alloc.nil()
                } else {
                    args.print(cfg, alloc).parens()
                };

                alloc.ctor(name).append(args.group())
            }
        }
    }
}

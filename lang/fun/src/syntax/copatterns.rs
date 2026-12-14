//! Copattern paths for Fun comatch clauses.
//!
//! Each path contains one or more destructor observations.
//! Destructor arguments reuse the nested pattern syntax.
//! Type annotations describe the input codata type of each path.

use crate::syntax::patterns::*;
use crate::syntax::*;
use crate::traits::*;
use printer::tokens::DOT;
use printer::*;

use derivative::Derivative;
use miette::SourceSpan;

/// A non-empty copattern path Q.
///
/// Destructor represents D(P), while ObservationPath represents D(P).Q.
/// The clause body supplies the result of the final observation.
/// Source locations do not affect structural equality.
#[derive(Derivative, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub enum Copattern {
    /// The final destructor observation of a clause head.
    Destructor {
        /// The source range of the entire pattern.
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        name: Name,
        args: PatternVec,
        ty: Option<Ty>,
    },
    /// A destructor observation followed by further observations.
    ObservationPath {
        /// The source range of the entire pattern.
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        name: Name,
        args: PatternVec,
        /// The remaining observation path.
        path: Box<Copattern>,
        /// The input codata type of this path, when known.
        ty: Option<Ty>,
    },
}

impl OptTyped for Copattern {
    fn get_type(&self) -> Option<Ty> {
        match self {
            Copattern::Destructor { ty, .. } => ty.clone(),
            Copattern::ObservationPath { ty, .. } => ty.clone(),
        }
    }
}

impl UsedBinders for Copattern {
    fn used_binders(&self, used: &mut std::collections::HashSet<Var>) {
        match self {
            Copattern::Destructor { args, .. } => {
                args.used_binders(used);
            }
            Copattern::ObservationPath { args, path, .. } => {
                args.used_binders(used);
                path.used_binders(used);
            }
        }
    }
}

impl Print for Copattern {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        match self {
            Copattern::Destructor { name, args, .. } => {
                let args = if args.is_empty() {
                    alloc.nil()
                } else {
                    args.print(cfg, alloc).parens()
                };

                alloc.dtor(name).append(args.group())
            }
            Copattern::ObservationPath {
                name, args, path, ..
            } => {
                let args = if args.is_empty() {
                    alloc.nil()
                } else {
                    args.print(cfg, alloc).parens()
                };
                let path = path.print(cfg, alloc);

                alloc
                    .dtor(name)
                    .append(args.group())
                    .append(DOT)
                    .append(path)
            }
        }
    }
}

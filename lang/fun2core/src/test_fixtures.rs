//! Shared Core declarations and expected syntax for translation tests.

use core_lang::syntax::{
    AnyPattern, Chirality, Cns, Codata, CodataDeclaration, ContextBinding, CtorSig, Data,
    DataDeclaration, DtorSig, Identifier, NestedClause, NestedXCase, Pattern, Prd, Term, Ty,
    TypingContext, XVar, Xtor,
};
use core_macros::{covar, cut, lit};
use std::rc::Rc;

pub(crate) fn list_i64() -> DataDeclaration {
    let list_ty = Ty::Decl(Identifier::new("List[i64]".to_string()));

    DataDeclaration {
        dat: Data,
        name: Identifier::new("List[i64]".to_string()),
        xtors: vec![
            CtorSig {
                xtor: Data,
                name: Identifier::new("Nil".to_string()),
                args: TypingContext::default(),
            },
            CtorSig {
                xtor: Data,
                name: Identifier::new("Cons".to_string()),
                args: TypingContext {
                    bindings: vec![
                        ContextBinding {
                            var: Identifier::new("x".to_string()),
                            chi: Chirality::Prd,
                            ty: Ty::I64,
                        },
                        ContextBinding {
                            var: Identifier::new("xs".to_string()),
                            chi: Chirality::Prd,
                            ty: list_ty,
                        },
                    ],
                },
            },
        ],
    }
}

pub(crate) fn lpair_i64() -> CodataDeclaration {
    CodataDeclaration {
        dat: Codata,
        name: Identifier::new("LPair[i64, i64]".to_string()),
        xtors: ["fst", "snd"]
            .into_iter()
            .map(|name| DtorSig {
                xtor: Codata,
                name: Identifier::new(name.to_string()),
                args: TypingContext {
                    // Each Core destructor has a final result-consumer position.
                    bindings: vec![ContextBinding {
                        var: Identifier::new("result".to_string()),
                        chi: Chirality::Cns,
                        ty: Ty::I64,
                    }],
                },
            })
            .collect(),
    }
}

pub(crate) fn expected_lpair(first: &str, second: &str) -> Term<Prd> {
    let pair_ty = Ty::Decl(Identifier::new("LPair[i64, i64]".to_string()));
    let clauses = [("fst", 1, first), ("snd", 2, second)]
        .into_iter()
        .map(|(name, value, consumer)| {
            let alpha = Identifier::new(consumer.to_string());

            NestedClause {
                pattern: AnyPattern::Consumer(Pattern::Xtor(Xtor {
                    prdcns: Cns,
                    name: Identifier::new(name.to_string()),
                    args: vec![AnyPattern::Consumer(Pattern::XVar(XVar::covar(
                        alpha.clone(),
                        Ty::I64,
                    )))],
                    ty: pair_ty.clone(),
                })),
                body: Rc::new(cut!(lit!(value), covar!(alpha)).into()),
            }
        })
        .collect();

    NestedXCase {
        prdcns: Prd,
        clauses,
        ty: pair_ty,
    }
    .into()
}

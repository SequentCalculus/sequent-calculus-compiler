use crate::types::compile_ty;
use core_lang::{
    pattern_typing::PatternSignature,
    syntax::{AnyPattern, Chirality, Cns, Identifier, Pattern as CorePattern, Prd, XVar, Xtor},
};
use fun::syntax::patterns::Pattern as FunPattern;

/// Translates an annotated Fun pattern into a nested Core pattern.
///
/// Uses the expected chirality for binders and wildcards.
/// Constructor argument chiralities come from the declared signature.
///
/// # Panics
///
/// Panics if required type annotations or constructor signatures are missing,
/// or a constructor violates the checked chirality or arity.
pub fn compile_pattern(
    pattern: FunPattern,
    expected_chi: Chirality,
    signature: &PatternSignature<'_>,
) -> AnyPattern {
    match pattern {
        // Preserve the binder's name and type, using the chirality of its checked position.
        FunPattern::XVar(xvar) => {
            let ty = compile_ty(
                &xvar
                    .ty
                    .expect("Types should be annotated before translation"),
            );
            let var = Identifier::new(xvar.var);
            match expected_chi {
                Chirality::Prd => AnyPattern::Producer(CorePattern::XVar(XVar {
                    prdcns: Prd,
                    var,
                    ty,
                })),
                Chirality::Cns => AnyPattern::Consumer(CorePattern::XVar(XVar {
                    prdcns: Cns,
                    var,
                    ty,
                })),
            }
        }
        // Translate the wildcard using its annotated type and the chirality of its position.
        FunPattern::Wildcard { ty, .. } => {
            let ty = compile_ty(&ty.expect("Types should be annotated before translation"));
            match expected_chi {
                Chirality::Prd => AnyPattern::Producer(CorePattern::Wildcard { chi: Prd, ty }),
                Chirality::Cns => AnyPattern::Consumer(CorePattern::Wildcard { chi: Cns, ty }),
            }
        }
        // Translate constructor arguments recursively using their declared positions.
        FunPattern::Constructor { name, args, ty, .. } => {
            let ty = compile_ty(&ty.expect("Types should be annotated before translation"));
            let name = Identifier::new(name);
            assert!(expected_chi == Chirality::Prd);

            let arg_context = signature
                .xtor_context_by_name(&ty, &Chirality::Prd, &name)
                .expect("Constructor signature should exist after type checking");

            let mut core_patterns = vec![];
            assert!(args.len() == arg_context.bindings.len());
            for (fun_pattern, binding) in args.into_iter().zip(arg_context.bindings.iter()) {
                core_patterns.push(compile_pattern(fun_pattern, binding.chi.clone(), signature));
            }

            AnyPattern::Producer(CorePattern::Xtor(Xtor {
                prdcns: Prd,
                name,
                args: core_patterns,
                ty,
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_lang::syntax::{
        ContextBinding, CtorSig, Data, DataDeclaration, Ty as CoreTy, TypingContext,
    };
    use fun::syntax::{
        Chirality as FunChirality, Ty as FunTy, TypeArgs, XVar as FunXVar, util::dummy_span,
    };

    fn fun_ty(name: &str) -> FunTy {
        FunTy::mk_decl(name, TypeArgs::default())
    }

    fn core_ty(name: &str) -> CoreTy {
        CoreTy::Decl(Identifier::new(name.to_string()))
    }

    fn binder(name: &str, chi: FunChirality, ty: FunTy) -> FunPattern {
        FunPattern::XVar(FunXVar {
            span: dummy_span(),
            var: name.to_string(),
            ty: Some(ty),
            chi: Some(chi),
        })
    }

    fn wildcard(ty: FunTy) -> FunPattern {
        FunPattern::Wildcard {
            span: dummy_span(),
            ty: Some(ty),
        }
    }

    fn constructor(name: &str, args: Vec<FunPattern>, ty: FunTy) -> FunPattern {
        FunPattern::Constructor {
            span: dummy_span(),
            name: name.to_string(),
            args,
            ty: Some(ty),
        }
    }

    fn producer(name: &str, ty: CoreTy) -> AnyPattern {
        AnyPattern::Producer(CorePattern::XVar(XVar::var(
            Identifier::new(name.to_string()),
            ty,
        )))
    }

    fn consumer(name: &str, ty: CoreTy) -> AnyPattern {
        AnyPattern::Consumer(CorePattern::XVar(XVar::covar(
            Identifier::new(name.to_string()),
            ty,
        )))
    }

    fn core_constructor(name: &str, args: Vec<AnyPattern>, ty: CoreTy) -> AnyPattern {
        AnyPattern::Producer(CorePattern::Xtor(Xtor {
            prdcns: Prd,
            name: Identifier::new(name.to_string()),
            args,
            ty,
        }))
    }

    fn field(name: &str, chi: Chirality, ty: CoreTy) -> ContextBinding {
        ContextBinding {
            var: Identifier::new(name.to_string()),
            chi,
            ty,
        }
    }

    fn ctor_sig(name: &str, bindings: Vec<ContextBinding>) -> CtorSig {
        CtorSig {
            xtor: Data,
            name: Identifier::new(name.to_string()),
            args: TypingContext { bindings },
        }
    }

    fn declarations() -> Vec<DataDeclaration> {
        vec![
            // Deliberately reuse Succ with a different signature in another type.
            DataDeclaration {
                dat: Data,
                name: Identifier::new("Other".to_string()),
                xtors: vec![ctor_sig(
                    "Succ",
                    vec![field("continuation", Chirality::Cns, core_ty("Nat"))],
                )],
            },
            DataDeclaration {
                dat: Data,
                name: Identifier::new("Nat".to_string()),
                xtors: vec![
                    ctor_sig("Zero", vec![]),
                    ctor_sig("Succ", vec![field("pred", Chirality::Prd, core_ty("Nat"))]),
                ],
            },
            DataDeclaration {
                dat: Data,
                name: Identifier::new("Request".to_string()),
                xtors: vec![ctor_sig(
                    "Send",
                    vec![
                        field("payload", Chirality::Prd, core_ty("Nat")),
                        field("reply", Chirality::Cns, core_ty("Nat")),
                    ],
                )],
            },
        ]
    }

    #[test]
    fn producer_binder_preserves_name_and_type() {
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &[],
        };
        let pattern = binder("x", FunChirality::Prd, fun_ty("Nat"));

        let actual = compile_pattern(pattern, Chirality::Prd, &signature);

        assert_eq!(actual, producer("x", core_ty("Nat")));
    }

    #[test]
    fn consumer_binder_preserves_name_and_type() {
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &[],
        };
        let pattern = binder("alpha", FunChirality::Cns, FunTy::mk_i64());

        let actual = compile_pattern(pattern, Chirality::Cns, &signature);

        assert_eq!(actual, consumer("alpha", CoreTy::I64));
    }

    #[test]
    fn producer_wildcard_uses_the_expected_chirality() {
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &[],
        };

        let actual = compile_pattern(wildcard(fun_ty("Nat")), Chirality::Prd, &signature);

        assert_eq!(
            actual,
            AnyPattern::Producer(CorePattern::Wildcard {
                chi: Prd,
                ty: core_ty("Nat"),
            })
        );
    }

    #[test]
    fn consumer_wildcard_uses_the_expected_chirality() {
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &[],
        };

        let actual = compile_pattern(wildcard(FunTy::mk_i64()), Chirality::Cns, &signature);

        assert_eq!(
            actual,
            AnyPattern::Consumer(CorePattern::Wildcard {
                chi: Cns,
                ty: CoreTy::I64,
            })
        );
    }

    #[test]
    fn nullary_constructor_has_an_empty_pattern_vector() {
        let data_types = declarations();
        let signature = PatternSignature {
            data_types: &data_types,
            codata_types: &[],
        };

        let actual = compile_pattern(
            constructor("Zero", vec![], fun_ty("Nat")),
            Chirality::Prd,
            &signature,
        );

        assert_eq!(actual, core_constructor("Zero", vec![], core_ty("Nat")));
    }

    #[test]
    fn nested_constructors_preserve_structure_and_binder_names() {
        let data_types = declarations();
        let signature = PatternSignature {
            data_types: &data_types,
            codata_types: &[],
        };
        let pattern = constructor(
            "Succ",
            vec![constructor(
                "Succ",
                vec![binder("x", FunChirality::Prd, fun_ty("Nat"))],
                fun_ty("Nat"),
            )],
            fun_ty("Nat"),
        );

        let actual = compile_pattern(pattern, Chirality::Prd, &signature);

        let expected = core_constructor(
            "Succ",
            vec![core_constructor(
                "Succ",
                vec![producer("x", core_ty("Nat"))],
                core_ty("Nat"),
            )],
            core_ty("Nat"),
        );

        assert_eq!(actual, expected);
    }

    #[test]
    fn constructor_lookup_is_scoped_to_the_owning_type() {
        let data_types = declarations();
        let signature = PatternSignature {
            data_types: &data_types,
            codata_types: &[],
        };
        let pattern = constructor("Succ", vec![wildcard(fun_ty("Nat"))], fun_ty("Other"));

        let actual = compile_pattern(pattern, Chirality::Prd, &signature);

        let expected = core_constructor(
            "Succ",
            vec![AnyPattern::Consumer(CorePattern::Wildcard {
                chi: Cns,
                ty: core_ty("Nat"),
            })],
            core_ty("Other"),
        );

        assert_eq!(actual, expected);
    }

    #[test]
    fn mixed_arguments_preserve_order_and_both_chiralities() {
        let data_types = declarations();
        let signature = PatternSignature {
            data_types: &data_types,
            codata_types: &[],
        };
        let pattern = constructor(
            "Send",
            vec![
                constructor(
                    "Succ",
                    vec![binder("x", FunChirality::Prd, fun_ty("Nat"))],
                    fun_ty("Nat"),
                ),
                binder("alpha", FunChirality::Cns, fun_ty("Nat")),
            ],
            fun_ty("Request"),
        );

        let actual = compile_pattern(pattern, Chirality::Prd, &signature);

        let expected = core_constructor(
            "Send",
            vec![
                core_constructor("Succ", vec![producer("x", core_ty("Nat"))], core_ty("Nat")),
                consumer("alpha", core_ty("Nat")),
            ],
            core_ty("Request"),
        );

        assert_eq!(actual, expected);
    }

    #[test]
    fn wildcard_arguments_get_their_chirality_from_the_signature() {
        let data_types = declarations();
        let signature = PatternSignature {
            data_types: &data_types,
            codata_types: &[],
        };
        let pattern = constructor(
            "Send",
            vec![wildcard(fun_ty("Nat")), wildcard(fun_ty("Nat"))],
            fun_ty("Request"),
        );

        let actual = compile_pattern(pattern, Chirality::Prd, &signature);

        let expected = core_constructor(
            "Send",
            vec![
                AnyPattern::Producer(CorePattern::Wildcard {
                    chi: Prd,
                    ty: core_ty("Nat"),
                }),
                AnyPattern::Consumer(CorePattern::Wildcard {
                    chi: Cns,
                    ty: core_ty("Nat"),
                }),
            ],
            core_ty("Request"),
        );

        assert_eq!(actual, expected);
    }

    #[test]
    fn instantiated_types_are_used_for_constructor_lookup() {
        let list = FunTy::mk_decl("List", TypeArgs::mk(vec![FunTy::mk_i64()]));
        let data_types = vec![DataDeclaration {
            dat: Data,
            name: Identifier::new("List[i64]".to_string()),
            xtors: vec![ctor_sig(
                "Cons",
                vec![
                    field("element", Chirality::Prd, CoreTy::I64),
                    field("rest", Chirality::Prd, core_ty("List[i64]")),
                ],
            )],
        }];
        let signature = PatternSignature {
            data_types: &data_types,
            codata_types: &[],
        };
        let pattern = constructor(
            "Cons",
            vec![
                binder("value", FunChirality::Prd, FunTy::mk_i64()),
                wildcard(list.clone()),
            ],
            list,
        );

        let actual = compile_pattern(pattern, Chirality::Prd, &signature);

        let expected = core_constructor(
            "Cons",
            vec![
                producer("value", CoreTy::I64),
                AnyPattern::Producer(CorePattern::Wildcard {
                    chi: Prd,
                    ty: core_ty("List[i64]"),
                }),
            ],
            core_ty("List[i64]"),
        );

        assert_eq!(actual, expected);
    }

    #[test]
    #[should_panic(expected = "Types should be annotated before translation")]
    fn missing_type_annotation_violates_the_translation_contract() {
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &[],
        };
        let pattern = FunPattern::Wildcard {
            span: dummy_span(),
            ty: None,
        };

        compile_pattern(pattern, Chirality::Prd, &signature);
    }

    #[test]
    #[should_panic(expected = "Constructor signature should exist after type checking")]
    fn missing_constructor_signature_violates_the_translation_contract() {
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &[],
        };

        compile_pattern(
            constructor("Zero", vec![], fun_ty("Nat")),
            Chirality::Prd,
            &signature,
        );
    }

    #[test]
    #[should_panic]
    fn constructor_in_a_consumer_position_violates_the_translation_contract() {
        let data_types = declarations();
        let signature = PatternSignature {
            data_types: &data_types,
            codata_types: &[],
        };

        compile_pattern(
            constructor("Zero", vec![], fun_ty("Nat")),
            Chirality::Cns,
            &signature,
        );
    }

    #[test]
    #[should_panic]
    fn wrong_constructor_arity_violates_the_translation_contract() {
        let data_types = declarations();
        let signature = PatternSignature {
            data_types: &data_types,
            codata_types: &[],
        };

        compile_pattern(
            constructor("Succ", vec![], fun_ty("Nat")),
            Chirality::Prd,
            &signature,
        );
    }
}

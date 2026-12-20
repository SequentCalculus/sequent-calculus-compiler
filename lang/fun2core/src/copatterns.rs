//! Translation of annotated Fun comatch heads into nested Core consumer patterns.
//!
//! Observation paths become nested destructor patterns.
//! An outer wildcard becomes a binder for the entire incoming consumer.

use crate::patterns::compile_pattern;
use crate::types::compile_ty;
use core_lang::{
    pattern_typing::PatternSignature,
    syntax::{AnyPattern, Chirality, Cns, Identifier, Pattern as CorePattern, XVar, Xtor},
};
use fun::syntax::copatterns::Copattern as FunCopattern;

/// Translates an annotated Fun comatch head into a nested Core consumer pattern.
///
/// The caller supplies a fresh closing consumer whose type matches the clause body.
/// Core destructor signatures must include their appended result-consumer position.
///
/// A final observation binds the closing consumer directly.
/// Further observations become nested patterns in the result-consumer position.
/// A wildcard binds the entire incoming consumer.
///
/// # Panics
///
/// Panics if required type annotations or destructor signatures are missing,
/// or checked chirality, arity or type invariants are violated.
pub fn compile_copattern(
    copattern: FunCopattern,
    alpha: XVar<Cns>,
    signature: &PatternSignature<'_>,
) -> CorePattern<Cns> {
    match copattern {
        FunCopattern::Destructor { name, args, ty, .. } => {
            let ty = compile_ty(&ty.expect("Types should be annotated before translation"));
            let name = Identifier::new(name);

            let arg_context = signature
                .xtor_context_by_name(&ty, &Chirality::Cns, &name)
                .expect("Destructor signature should exist after type checking");
            // Separate explicit argument positions from the generated result consumer.
            let (result_binding, argument_bindings) = arg_context
                .bindings
                .split_last()
                .expect("A Core destructor signature must contain its result consumer");
            assert!(result_binding.chi == Chirality::Cns);
            assert!(result_binding.ty == alpha.ty);
            assert!(args.len() == argument_bindings.len());

            let mut core_patterns = vec![];
            for (fun_pattern, binding) in args.into_iter().zip(argument_bindings.iter()) {
                core_patterns.push(compile_pattern(fun_pattern, binding.chi.clone(), signature));
            }

            // Append the binder for the result of the final observation.
            core_patterns.push(AnyPattern::Consumer(CorePattern::XVar(alpha)));

            CorePattern::Xtor(Xtor {
                prdcns: Cns,
                name,
                args: core_patterns,
                ty,
            })
        }
        FunCopattern::ObservationPath {
            name,
            args,
            path,
            ty,
            ..
        } => {
            let ty = compile_ty(&ty.expect("Types should be annotated before translation"));
            let name = Identifier::new(name);

            let arg_context = signature
                .xtor_context_by_name(&ty, &Chirality::Cns, &name)
                .expect("Destructor signature should exist after type checking");
            // Separate explicit argument positions from the generated result consumer.
            let (result_binding, argument_bindings) = arg_context
                .bindings
                .split_last()
                .expect("A Core destructor signature must contain its result consumer");
            assert!(result_binding.chi == Chirality::Cns);
            assert!(args.len() == argument_bindings.len());

            let mut core_patterns = vec![];
            for (fun_pattern, binding) in args.into_iter().zip(argument_bindings.iter()) {
                core_patterns.push(compile_pattern(fun_pattern, binding.chi.clone(), signature));
            }

            // Close the remaining path with the same consumer used for the clause body.
            let rest_pattern = compile_copattern(*path, alpha, signature);
            // The remaining path must consume the result type of the current observation.
            assert_eq!(rest_pattern.ty(), &result_binding.ty);

            // Use the translated remaining path as the consumer of this observation's result.
            core_patterns.push(AnyPattern::Consumer(rest_pattern));

            CorePattern::Xtor(Xtor {
                prdcns: Cns,
                name,
                args: core_patterns,
                ty,
            })
        }
        FunCopattern::Wildcard { ty, .. } => {
            let ty = compile_ty(&ty.expect("Types should be annotated before translation"));
            assert!(alpha.ty == ty);

            // Bind the entire incoming consumer so the body can forward its result to it.
            CorePattern::XVar(alpha)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_lang::syntax::{
        Codata, CodataDeclaration, ContextBinding, CtorSig, Data, DataDeclaration, DtorSig, Prd,
        Ty as CoreTy, TypingContext,
    };
    use fun::syntax::{
        Chirality as FunChirality, Ty as FunTy, TypeArgs, XVar as FunXVar,
        patterns::Pattern as FunPattern, util::dummy_span,
    };

    fn fun_ty(name: &str) -> FunTy {
        FunTy::mk_decl(name, TypeArgs::default())
    }

    fn core_ty(name: &str) -> CoreTy {
        CoreTy::Decl(Identifier::new(name.to_string()))
    }

    fn closing_consumer(name: &str, ty: &str) -> XVar<Cns> {
        XVar::covar(Identifier::new(name.to_string()), core_ty(ty))
    }

    fn binder(name: &str, chi: FunChirality, ty: &str) -> FunPattern {
        FunPattern::XVar(FunXVar {
            span: dummy_span(),
            var: name.to_string(),
            chi: Some(chi),
            ty: Some(fun_ty(ty)),
        })
    }

    fn wildcard(ty: &str) -> FunPattern {
        FunPattern::Wildcard {
            span: dummy_span(),
            ty: Some(fun_ty(ty)),
        }
    }

    fn succ(pattern: FunPattern) -> FunPattern {
        FunPattern::Constructor {
            span: dummy_span(),
            name: "Succ".to_string(),
            args: vec![pattern],
            ty: Some(fun_ty("Nat")),
        }
    }

    fn observation(name: &str, args: Vec<FunPattern>, input: &str) -> FunCopattern {
        FunCopattern::Destructor {
            span: dummy_span(),
            name: name.to_string(),
            args,
            ty: Some(fun_ty(input)),
        }
    }

    fn path(name: &str, args: Vec<FunPattern>, input: &str, rest: FunCopattern) -> FunCopattern {
        FunCopattern::ObservationPath {
            span: dummy_span(),
            name: name.to_string(),
            args,
            path: Box::new(rest),
            ty: Some(fun_ty(input)),
        }
    }

    fn producer(name: &str, ty: &str) -> AnyPattern {
        AnyPattern::Producer(CorePattern::XVar(XVar::var(
            Identifier::new(name.to_string()),
            core_ty(ty),
        )))
    }

    fn consumer(name: &str, ty: &str) -> AnyPattern {
        AnyPattern::Consumer(CorePattern::XVar(closing_consumer(name, ty)))
    }

    fn core_succ(pattern: AnyPattern) -> AnyPattern {
        AnyPattern::Producer(CorePattern::Xtor(Xtor {
            prdcns: Prd,
            name: Identifier::new("Succ".to_string()),
            args: vec![pattern],
            ty: core_ty("Nat"),
        }))
    }

    fn core_observation(name: &str, args: Vec<AnyPattern>, input: &str) -> CorePattern<Cns> {
        CorePattern::Xtor(Xtor {
            prdcns: Cns,
            name: Identifier::new(name.to_string()),
            args,
            ty: core_ty(input),
        })
    }

    fn field(name: &str, chi: Chirality, ty: &str) -> ContextBinding {
        ContextBinding {
            var: Identifier::new(name.to_string()),
            chi,
            ty: core_ty(ty),
        }
    }

    fn dtor(name: &str, mut arguments: Vec<ContextBinding>, result: &str) -> DtorSig {
        // Core signatures already contain the generated result-consumer position.
        arguments.push(field("result", Chirality::Cns, result));

        DtorSig {
            xtor: Codata,
            name: Identifier::new(name.to_string()),
            args: TypingContext {
                bindings: arguments,
            },
        }
    }

    fn data_declarations() -> Vec<DataDeclaration> {
        vec![DataDeclaration {
            dat: Data,
            name: Identifier::new("Nat".to_string()),
            xtors: vec![CtorSig {
                xtor: Data,
                name: Identifier::new("Succ".to_string()),
                args: TypingContext {
                    bindings: vec![field("pred", Chirality::Prd, "Nat")],
                },
            }],
        }]
    }

    fn codata_declarations() -> Vec<CodataDeclaration> {
        vec![
            CodataDeclaration {
                dat: Codata,
                name: Identifier::new("Stream".to_string()),
                xtors: vec![dtor("head", vec![], "Nat"), dtor("tail", vec![], "Stream")],
            },
            CodataDeclaration {
                dat: Codata,
                name: Identifier::new("Fun".to_string()),
                xtors: vec![dtor(
                    "apply",
                    vec![field("argument", Chirality::Prd, "Nat")],
                    "Stream",
                )],
            },
            CodataDeclaration {
                dat: Codata,
                name: Identifier::new("Channel".to_string()),
                xtors: vec![dtor(
                    "send",
                    vec![
                        field("payload", Chirality::Prd, "Nat"),
                        field("reply", Chirality::Cns, "Nat"),
                    ],
                    "Nat",
                )],
            },
        ]
    }

    #[test]
    fn outer_wildcard_binds_the_supplied_consumer() {
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &[],
        };
        let copattern = FunCopattern::Wildcard {
            span: dummy_span(),
            ty: Some(fun_ty("Fun")),
        };
        let mut alpha = closing_consumer("finish", "Fun");
        alpha.var.id = 42;
        let expected = CorePattern::XVar(alpha.clone());

        let actual = compile_copattern(copattern, alpha, &signature);

        assert_eq!(actual, expected);
    }

    #[test]
    fn nullary_destructor_appends_the_result_consumer() {
        let codata_types = codata_declarations();
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &codata_types,
        };

        let actual = compile_copattern(
            observation("head", vec![], "Stream"),
            closing_consumer("finish", "Nat"),
            &signature,
        );

        assert_eq!(
            actual,
            core_observation("head", vec![consumer("finish", "Nat")], "Stream")
        );
    }

    #[test]
    fn short_path_closes_at_the_destructor_return_type() {
        let codata_types = codata_declarations();
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &codata_types,
        };
        let copattern = observation("apply", vec![binder("x", FunChirality::Prd, "Nat")], "Fun");

        let actual = compile_copattern(copattern, closing_consumer("finish", "Stream"), &signature);

        assert_eq!(
            actual,
            core_observation(
                "apply",
                vec![producer("x", "Nat"), consumer("finish", "Stream")],
                "Fun",
            )
        );
    }

    #[test]
    fn nested_and_mixed_arguments_precede_the_result_consumer() {
        let data_types = data_declarations();
        let codata_types = codata_declarations();
        let signature = PatternSignature {
            data_types: &data_types,
            codata_types: &codata_types,
        };
        let copattern = observation(
            "send",
            vec![
                succ(binder("x", FunChirality::Prd, "Nat")),
                binder("reply_to", FunChirality::Cns, "Nat"),
            ],
            "Channel",
        );

        let actual = compile_copattern(copattern, closing_consumer("finish", "Nat"), &signature);

        assert_eq!(
            actual,
            core_observation(
                "send",
                vec![
                    core_succ(producer("x", "Nat")),
                    consumer("reply_to", "Nat"),
                    consumer("finish", "Nat"),
                ],
                "Channel",
            )
        );
    }

    #[test]
    fn argument_wildcards_use_the_signature_chiralities() {
        let codata_types = codata_declarations();
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &codata_types,
        };
        let copattern = observation("send", vec![wildcard("Nat"), wildcard("Nat")], "Channel");

        let actual = compile_copattern(copattern, closing_consumer("finish", "Nat"), &signature);

        assert_eq!(
            actual,
            core_observation(
                "send",
                vec![
                    AnyPattern::Producer(CorePattern::Wildcard {
                        chi: Prd,
                        ty: core_ty("Nat"),
                    }),
                    AnyPattern::Consumer(CorePattern::Wildcard {
                        chi: Cns,
                        ty: core_ty("Nat"),
                    }),
                    consumer("finish", "Nat"),
                ],
                "Channel",
            )
        );
    }

    #[test]
    fn two_observations_become_nested_destructor_patterns() {
        let codata_types = codata_declarations();
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &codata_types,
        };
        let copattern = path(
            "tail",
            vec![],
            "Stream",
            observation("head", vec![], "Stream"),
        );

        let actual = compile_copattern(copattern, closing_consumer("finish", "Nat"), &signature);

        let head = core_observation("head", vec![consumer("finish", "Nat")], "Stream");
        let expected = core_observation("tail", vec![AnyPattern::Consumer(head)], "Stream");

        assert_eq!(actual, expected);
    }

    #[test]
    fn longer_paths_keep_the_same_closing_consumer_and_input_types() {
        let data_types = data_declarations();
        let codata_types = codata_declarations();
        let signature = PatternSignature {
            data_types: &data_types,
            codata_types: &codata_types,
        };
        let copattern = path(
            "apply",
            vec![succ(binder("x", FunChirality::Prd, "Nat"))],
            "Fun",
            path(
                "tail",
                vec![],
                "Stream",
                observation("head", vec![], "Stream"),
            ),
        );

        let actual = compile_copattern(copattern, closing_consumer("finish", "Nat"), &signature);

        let head = core_observation("head", vec![consumer("finish", "Nat")], "Stream");
        let tail = core_observation("tail", vec![AnyPattern::Consumer(head)], "Stream");
        let expected = core_observation(
            "apply",
            vec![core_succ(producer("x", "Nat")), AnyPattern::Consumer(tail)],
            "Fun",
        );

        assert_eq!(actual, expected);

        let mut bindings = vec![];
        actual.collect_binders(&mut bindings);

        assert_eq!(
            bindings,
            vec![
                field("x", Chirality::Prd, "Nat"),
                field("finish", Chirality::Cns, "Nat"),
            ]
        );
    }

    #[test]
    #[should_panic(expected = "Types should be annotated before translation")]
    fn missing_annotation_violates_the_translation_contract() {
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &[],
        };
        let copattern = FunCopattern::Wildcard {
            span: dummy_span(),
            ty: None,
        };

        compile_copattern(copattern, closing_consumer("finish", "Fun"), &signature);
    }

    #[test]
    #[should_panic(expected = "Destructor signature should exist after type checking")]
    fn missing_destructor_signature_violates_the_translation_contract() {
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &[],
        };

        compile_copattern(
            observation("head", vec![], "Stream"),
            closing_consumer("finish", "Nat"),
            &signature,
        );
    }

    #[test]
    #[should_panic]
    fn wrong_final_consumer_type_violates_the_translation_contract() {
        let codata_types = codata_declarations();
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &codata_types,
        };

        compile_copattern(
            observation("head", vec![], "Stream"),
            closing_consumer("finish", "Stream"),
            &signature,
        );
    }

    #[test]
    #[should_panic]
    fn wrong_wildcard_consumer_type_violates_the_translation_contract() {
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &[],
        };
        let copattern = FunCopattern::Wildcard {
            span: dummy_span(),
            ty: Some(fun_ty("Fun")),
        };

        compile_copattern(copattern, closing_consumer("finish", "Nat"), &signature);
    }

    #[test]
    #[should_panic]
    fn wrong_destructor_arity_violates_the_translation_contract() {
        let codata_types = codata_declarations();
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &codata_types,
        };

        compile_copattern(
            observation("apply", vec![], "Fun"),
            closing_consumer("finish", "Stream"),
            &signature,
        );
    }

    #[test]
    #[should_panic]
    fn incompatible_observation_input_type_violates_the_translation_contract() {
        let codata_types = codata_declarations();
        let signature = PatternSignature {
            data_types: &[],
            codata_types: &codata_types,
        };

        // apply returns Stream, but the following send pattern consumes Channel.
        let copattern = path(
            "apply",
            vec![wildcard("Nat")],
            "Fun",
            observation("send", vec![wildcard("Nat"), wildcard("Nat")], "Channel"),
        );

        compile_copattern(copattern, closing_consumer("finish", "Nat"), &signature);
    }
}

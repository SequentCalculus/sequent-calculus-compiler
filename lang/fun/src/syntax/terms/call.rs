//! This module defines the call of a top-level function in Fun.

use derivative::Derivative;
use miette::SourceSpan;
use printer::*;

use crate::syntax::*;
use crate::traits::*;
use crate::typing::inference::{
    ChoiceId, TypeInference, TypeInferenceState, TypeVarMapping, VariationalConstraint, World,
};
use crate::typing::*;

use std::collections::HashSet;

/// This struct defines the call of a top-level function in Fun. It consists of the name of the
/// top-level function to call, the type arguments, the arguments, and after typechecking also the inferred type.
///
/// Examples:
///
/// `fac(10)`, calls the top-level function `fac` with argument `10`.
///
/// `id[i64](x)` calls the top-level function `id` with type argument `i64` and argument `x`.
#[derive(Derivative, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub struct Call {
    /// The source location
    #[derivative(PartialEq = "ignore")]
    pub span: SourceSpan,
    /// The name of the top-level function being called
    pub name: Name,
    /// The type arguments
    pub type_args: TypeArgs,
    /// The arguments
    pub args: Arguments,
    /// The (inferred) return type
    pub ret_ty: Option<Ty>,
    /// The potential choice identifier to resolve overloading
    pub choice_id: Option<ChoiceId>,
}

impl OptTyped for Call {
    fn get_type(&self) -> Option<Ty> {
        self.ret_ty.clone()
    }
}

impl Print for Call {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        self.name
            .print(cfg, alloc)
            .append(self.type_args.print(cfg, alloc))
            .append(self.args.print(cfg, alloc).parens().group())
    }
}

impl From<Call> for Term {
    fn from(value: Call) -> Self {
        Term::Call(value)
    }
}

impl TypeInference for Call {
    fn collect_constraints(
        &mut self,
        state: &mut TypeInferenceState,
        context: &TypingContext,
        expected_ty: Ty,
    ) -> Result<(), Error> {
        let Some(signatures) = state.symbol_table.defs.get(&self.name).cloned() else {
            return Err(Error::Undefined {
                span: Some(self.span),
                name: self.name.clone(),
            });
        };
        self.ret_ty = Some(expected_ty.clone());

        // omitted type arguments are fresh type variables, which all overloads share
        self.type_args.check(&mut state.symbol_table)?;
        let explicit_type_args = !self.type_args.args.is_empty();
        if !explicit_type_args {
            let max_arity = signatures
                .iter()
                .map(|(type_params, _, _)| type_params.bindings.len())
                .max()
                .unwrap_or(0);
            self.type_args.args = (0..max_arity)
                .map(|_| state.fresh_names.fresh_ty_var())
                .collect();
        }

        match signatures.as_slice() {
            [] => panic!("encountered a function definition with no signature(s)"),
            [signature] => {
                let (params, ret_ty) = self.instantiate_signature(signature, explicit_type_args)?;
                self.collect_call_constraints(&params, &ret_ty, state, context, expected_ty)
            }
            _ => self.collect_overloaded_call_constraints(
                &signatures,
                explicit_type_args,
                state,
                context,
                expected_ty,
            ),
        }
    }

    fn insert_inferred_types(
        &mut self,
        type_vars: &TypeVarMapping,
        symbol_table: &mut SymbolTable,
        world: &World,
    ) -> Result<(), Error> {
        self.args
            .insert_inferred_types(type_vars, symbol_table, world)?;

        let overload = self.choice_id.map_or(0, |choice| {
            *world.get(&choice).expect(
                "Although the function call had a choice_id, the choice id was not in the world",
            )
        });

        // the type arguments are those of the selected overload, which uses only the first of
        // the shared type variables, and they must fit the polarities of its type parameters
        let (type_params, _, _) = &symbol_table
            .defs
            .get(&self.name)
            .expect("Although the called function was found when collecting the constraints, it was not in the symbol table")[overload];
        let type_params = type_params.clone();
        self.type_args.args.truncate(type_params.bindings.len());
        for ty in &mut self.type_args.args {
            ty.insert_inferred(&Some(self.span), type_vars, symbol_table)?;
        }
        self.type_args.is_instance(&type_params, symbol_table)?;

        // insert the individual name of the function, if it is overloaded
        if self.choice_id.is_some() {
            self.name = symbol_table::overload_name(&self.name, &overload);
        }

        Ty::insert_inferred_annotation(&mut self.ret_ty, self.span, type_vars, symbol_table)
    }
}

impl Call {
    /// This function instantiates the type parameters of a signature with the type arguments of
    /// the call and returns the instantiated parameters and return type. Explicit type arguments
    /// must match the number of type parameters. Otherwise, the type arguments are the shared
    /// fresh type variables, of which the signature uses as many as it has type parameters.
    fn instantiate_signature(
        &self,
        (type_params, params, ret_ty): &(TypeParams, TypingContext, Ty),
        explicit_type_args: bool,
    ) -> Result<(TypingContext, Ty), Error> {
        let arity = type_params.bindings.len();
        if explicit_type_args && self.type_args.args.len() != arity {
            return Err(Error::WrongNumberOfTypeArguments {
                span: Some(self.span),
                expected: arity,
                got: self.type_args.args.len(),
            });
        }

        let instantiation: TypeVarMapping = type_params
            .names()
            .into_iter()
            .zip(self.type_args.args.iter().cloned())
            .collect();
        Ok((
            params.clone().subst_ty(&instantiation),
            ret_ty.clone().subst_ty(&instantiation),
        ))
    }

    /// This function collects the constraints for the call of a function that is not overloaded.
    /// - `params` are the parameters of the function.
    /// - `ret_ty` is the return type of the function.
    /// - `state` is the inference state.
    /// - `context` is the typing context of the call.
    /// - `expected_ty` is the type the call must have.
    fn collect_call_constraints(
        &mut self,
        params: &TypingContext,
        ret_ty: &Ty,
        state: &mut TypeInferenceState,
        context: &TypingContext,
        expected_ty: Ty,
    ) -> Result<(), Error> {
        state
            .constraints
            .push(VariationalConstraint::equal(expected_ty, ret_ty.clone()));

        self.args
            .collect_constraints(params, context, state, self.span)
    }

    /// This function collects the constraints for the call of an overloaded function. The call
    /// introduces a choice between the overloads, and the constraints linking the arguments and
    /// the return type to the signature of an overload hold only if this overload is selected.
    /// - `signatures` are the type parameters, parameters and return types of all overloads.
    /// - `explicit_type_args` is whether the type arguments of the call are given explicitly.
    /// - `state` is the inference state.
    /// - `context` is the typing context of the call.
    /// - `expected_ty` is the type the call must have.
    fn collect_overloaded_call_constraints(
        &mut self,
        signatures: &[(TypeParams, TypingContext, Ty)],
        explicit_type_args: bool,
        state: &mut TypeInferenceState,
        context: &TypingContext,
        expected_ty: Ty,
    ) -> Result<(), Error> {
        // setting the choice id to resolve the overload later
        let choice = state.new_choice(signatures.len());
        self.choice_id = Some(choice);

        // Whether an argument is a covariable does not depend on the overload, but only on how it
        // is bound in the context. A covariable argument has the type of the covariable. For a
        // producer argument, a fresh type variable stands for its type, so that the argument is
        // collected only once and only the link to the parameter types depends on the choice.
        let mut arg_types = Vec::with_capacity(self.args.entries.len());
        for arg in &mut self.args.entries {
            match arg {
                Term::XVar(variable) if is_covariable(variable, context) => arg_types.push((
                    Cns,
                    variable.collect_covariable_constraints(context, state)?,
                )),
                _ => arg_types.push((Prd, state.fresh_names.fresh_ty_var())),
            }
        }

        // the constraints are created for every alternative, and marked with the alternative made
        for (alternative, signature) in signatures.iter().enumerate() {
            // explicit type arguments rule out the overloads with a different number of type
            // parameters
            let (params, ret_ty) = match self.instantiate_signature(signature, explicit_type_args) {
                Ok(instance) => instance,
                Err(error) => {
                    state.constraints.push(VariationalConstraint::impossible_if(
                        choice,
                        alternative,
                        error,
                    ));
                    continue;
                }
            };

            // marking impossible overloads because of the arity mismatch
            if arg_types.len() != params.bindings.len() {
                state.constraints.push(VariationalConstraint::impossible_if(
                    choice,
                    alternative,
                    Error::WrongNumberOfArguments {
                        span: self.span,
                        expected: params.bindings.len(),
                        got: arg_types.len(),
                    },
                ));
                continue;
            }

            // each parameter is linked to its argument under the alternative selecting this
            // overload, an argument of the wrong chirality rules out this overload
            for ((arg_chi, arg_ty), param) in arg_types.iter().zip(params.bindings.iter()) {
                let constraint = match (arg_chi, &param.chi) {
                    (Prd, Prd) => VariationalConstraint::equal_if(
                        arg_ty.clone(),
                        param.ty.clone(),
                        choice,
                        alternative,
                    ),
                    (Cns, Cns) => VariationalConstraint::equal_if(
                        param.ty.clone(),
                        arg_ty.clone(),
                        choice,
                        alternative,
                    ),
                    (Cns, Prd) => VariationalConstraint::impossible_if(
                        choice,
                        alternative,
                        Error::ExpectedTermGotCovariable { span: self.span },
                    ),
                    (Prd, Cns) => VariationalConstraint::impossible_if(
                        choice,
                        alternative,
                        Error::ExpectedCovariableGotTerm { span: self.span },
                    ),
                };
                state.constraints.push(constraint);
            }

            // the return type is linked to the alternative
            state.constraints.push(VariationalConstraint::equal_if(
                expected_ty.clone(),
                ret_ty.clone(),
                choice,
                alternative,
            ));
        }

        // finally the producer arguments are collected against their type variables
        for (arg, (arg_chi, arg_ty)) in self.args.entries.iter_mut().zip(arg_types) {
            if arg_chi == Prd {
                arg.collect_constraints(state, context, arg_ty)?;
            }
        }

        Ok(())
    }
}

/// This function decides whether a (co)variable passed as argument is a covariable, i.e., whether
/// it is bound as a covariable in the context.
fn is_covariable(variable: &XVar, context: &TypingContext) -> bool {
    match &variable.chi {
        Some(chi) => *chi == Cns,
        None => context.lookup_covar(&variable.var, &variable.span).is_ok(),
    }
}

impl UsedBinders for Call {
    fn used_binders(&self, used: &mut HashSet<Var>) {
        self.args.entries.used_binders(used);
    }
}

#[cfg(test)]
mod test {
    use printer::Print;

    use crate::parser::fun;
    use crate::syntax::program::CheckedProgram;
    use crate::syntax::util::dummy_span;
    use crate::syntax::*;
    use crate::typing::inference::TypeInference;
    use crate::typing::inference::TypeInferenceState;
    use crate::typing::inference::VariationalConstraint;
    use crate::typing::*;

    #[test]
    fn inference_simple_def() {
        let mut symbol_table = SymbolTable::default();
        let mut typing_ctx = TypingContext::default();
        typing_ctx.add_var("x", Ty::mk_i64());
        symbol_table.defs.insert(
            "simple".to_owned(),
            vec![(TypeParams::default(), typing_ctx, Ty::mk_ty_var("out_type"))],
        );

        let mut term = Call {
            span: dummy_span(),
            name: "simple".to_owned(),
            type_args: TypeArgs::default(),
            args: Arguments {
                entries: vec![Lit::mk(5).into()],
            },
            ret_ty: None,
            choice_id: None,
        };

        let mut state = TypeInferenceState {
            symbol_table,
            fresh_names: Default::default(),
            constraints: Default::default(),
            choices: Default::default(),
        };

        term.collect_constraints(&mut state, &TypingContext::default(), Ty::mk_ty_var("x"))
            .unwrap();

        let expected = vec![
            VariationalConstraint::equal(Ty::mk_ty_var("x"), Ty::mk_ty_var("out_type")),
            VariationalConstraint::equal(Ty::mk_i64(), Ty::mk_i64()),
        ];

        let TypeInferenceState {
            constraints: result,
            ..
        } = state;

        assert_eq!(result, expected);
        assert_eq!(term.ret_ty, Some(Ty::mk_ty_var("x")))
    }

    #[test]
    fn inference_missing_def() {
        let mut term = Call {
            span: dummy_span(),
            name: "simple".to_owned(),
            type_args: TypeArgs::default(),
            args: Arguments {
                entries: vec![Lit::mk(5).into()],
            },
            ret_ty: None,
            choice_id: None,
        };

        let mut state = TypeInferenceState {
            symbol_table: Default::default(),
            fresh_names: Default::default(),
            constraints: Default::default(),
            choices: Default::default(),
        };

        let result =
            term.collect_constraints(&mut state, &TypingContext::default(), Ty::mk_ty_var("x"));

        assert!(
            result.is_err_and(|e| matches!(e, Error::Undefined { name, .. } if name == "simple"))
        )
    }

    fn example_simple() -> Call {
        Call {
            span: dummy_span(),
            name: "foo".to_string(),
            type_args: TypeArgs::default(),
            args: vec![].into(),
            ret_ty: None,
            choice_id: None,
        }
    }

    fn example_id() -> Call {
        Call {
            span: dummy_span(),
            name: "id".to_string(),
            type_args: TypeArgs::mk(vec![Ty::mk_i64()]),
            args: vec![XVar::mk("x").into()].into(),
            ret_ty: None,
            choice_id: None,
        }
    }

    #[test]
    fn display_simple() {
        assert_eq!(
            example_simple().print_to_string(Default::default()),
            "foo()"
        )
    }

    #[test]
    fn display_id() {
        assert_eq!(
            example_id().print_to_string(Default::default()),
            "id[i64](x)"
        )
    }

    #[test]
    fn parse_simple() {
        let parser = fun::TermParser::new();
        assert_eq!(parser.parse("foo()"), Ok(example_simple().into()));
    }

    #[test]
    fn parse_id() {
        let parser = fun::TermParser::new();
        assert_eq!(parser.parse("id[i64](x)"), Ok(example_id().into()));
    }

    fn example_extended() -> Call {
        Call {
            span: dummy_span(),
            name: "foo".to_string(),
            type_args: TypeArgs::default(),
            args: vec![Term::Lit(Lit::mk(2)).into(), XVar::mk("a").into()].into(),
            ret_ty: None,
            choice_id: None,
        }
    }

    #[test]
    fn display_extended() {
        assert_eq!(
            example_extended().print_to_string(Default::default()),
            "foo(2, a)"
        )
    }

    #[test]
    fn parse_extended() {
        let parser = fun::TermParser::new();
        assert_eq!(parser.parse("foo(2, a)"), Ok(example_extended().into()));
    }

    /// This function parses and checks a program.
    fn check(program: &str) -> Result<CheckedProgram, Error> {
        fun::ProgParser::new().parse(program).unwrap().check()
    }

    /// This function returns the body of a definition in a checked program.
    fn body_of(checked: &CheckedProgram, name: &str) -> Term {
        checked
            .defs
            .iter()
            .find(|def| def.name == name)
            .unwrap()
            .body
            .clone()
    }

    /// This function returns the call that is the body of `main` in a checked program.
    fn main_call(checked: &CheckedProgram) -> Call {
        match body_of(checked, "main") {
            Term::Call(call) => call,
            body => panic!("expected a call, got {body:?}"),
        }
    }

    const ID: &str = "def id[A+](x: A): A { x }\n";

    #[test]
    fn inference_generic_call_infers_type_args() {
        let checked = check(&format!("{ID}def main(): i64 {{ id(5) }}")).unwrap();
        assert_eq!(main_call(&checked).type_args.args, vec![Ty::mk_i64()]);
    }

    #[test]
    fn inference_generic_call_with_explicit_type_args() {
        let checked = check(&format!("{ID}def main(): i64 {{ id[i64](5) }}")).unwrap();
        assert_eq!(main_call(&checked).type_args.args, vec![Ty::mk_i64()]);
    }

    #[test]
    fn inference_explicit_type_arg_conflicts_with_argument() {
        let result = check(&format!(
            "data Unit {{ U }}\n{ID}def main(): i64 {{ id[Unit](5) }}"
        ));
        assert!(matches!(result, Err(Error::ConflictingTypes { .. })));
    }

    #[test]
    fn inference_inferred_type_arg_with_wrong_polarity_fails() {
        let result = check(&format!(
            "codata Box {{ get: i64 }}\n{ID}def main(): i64 {{ id(new {{ get => 5 }}).get }}"
        ));
        assert!(matches!(result, Err(Error::PolarityMismatch { .. })));
    }

    #[test]
    fn inference_type_args_for_non_generic_function_fail() {
        let result = check("def f(x: i64): i64 { x }\ndef main(): i64 { f[i64](5) }");
        assert!(matches!(
            result,
            Err(Error::WrongNumberOfTypeArguments { .. })
        ));
    }

    #[test]
    fn inference_polymorphic_recursion() {
        let checked = check(
            "data Pair[A, B] { Tup(a: A, b: B) }\n\
             def depth[A+](n: i64, x: A): i64 { if n == 0 { 0 } else { depth(n - 1, Tup(x, x)) } }\n\
             def main(): i64 { depth(3, 5) }",
        )
        .unwrap();
        assert_eq!(main_call(&checked).type_args.args, vec![Ty::mk_i64()]);

        let Term::IfC(ifc) = body_of(&checked, "depth") else {
            panic!("expected an if in the body of depth");
        };
        let Term::Call(recursive_call) = &*ifc.elsec else {
            panic!("expected the recursive call in the else branch");
        };
        let param = Ty::mk_decl("A", TypeArgs::default());
        assert_eq!(
            recursive_call.type_args.args,
            vec![Ty::mk_decl(
                "Pair",
                TypeArgs::mk(vec![param.clone(), param])
            )]
        );
    }

    const OVERLOADED_ID: &str = "def f(x: i64): i64 { x }\ndef f[A+](x: A): A { x }\n";

    #[test]
    fn inference_explicit_type_args_select_generic_overload() {
        let checked = check(&format!("{OVERLOADED_ID}def main(): i64 {{ f[i64](5) }}")).unwrap();
        let call = main_call(&checked);
        assert_eq!(call.name, "f_1");
        assert_eq!(call.type_args.args, vec![Ty::mk_i64()]);
    }

    #[test]
    fn inference_generic_and_non_generic_overload_are_ambiguous() {
        let result = check(&format!("{OVERLOADED_ID}def main(): i64 {{ f(5) }}"));
        assert!(matches!(
            result,
            Err(Error::AmbiguousOverloadResolution { .. })
        ));
    }

    const OVERLOADED_PAIR: &str = "data Pair[A, B] { Tup(a: A, b: B) }\n\
        def f[A+](x: A): A { x }\n\
        def f[A+, B+](x: A, y: B): Pair[A, B] { Tup(x, y) }\n";

    #[test]
    fn inference_generic_overloads_with_inferred_type_args() {
        let checked = check(&format!(
            "{OVERLOADED_PAIR}def main(): i64 {{ f(1, f(2)).case {{ Tup(a, b) => a + b }} }}"
        ))
        .unwrap();
        let Term::Case(case) = body_of(&checked, "main") else {
            panic!("expected a match in the body of main");
        };
        let Term::Call(outer) = &*case.scrutinee else {
            panic!("expected a call as scrutinee");
        };
        assert_eq!(outer.name, "f_1");
        assert_eq!(outer.type_args.args, vec![Ty::mk_i64(), Ty::mk_i64()]);
        let Term::Call(inner) = &outer.args.entries[1] else {
            panic!("expected a call as second argument");
        };
        assert_eq!(inner.name, "f_0");
        assert_eq!(inner.type_args.args, vec![Ty::mk_i64()]);
    }

    const OVERLOADED_BY_TYPE_PARAMS: &str =
        "def g(x: i64): i64 { x }\ndef g[A+](x: i64): i64 { x }\n";

    #[test]
    fn inference_overloads_differing_only_in_type_params() {
        let checked = check(&format!(
            "{OVERLOADED_BY_TYPE_PARAMS}def main(): i64 {{ g[i64](5) }}"
        ))
        .unwrap();
        let call = main_call(&checked);
        assert_eq!(call.name, "g_1");
        assert_eq!(call.type_args.args, vec![Ty::mk_i64()]);

        let result = check(&format!(
            "{OVERLOADED_BY_TYPE_PARAMS}def main(): i64 {{ g(5) }}"
        ));
        assert!(matches!(
            result,
            Err(Error::AmbiguousOverloadResolution { .. })
        ));
    }
}

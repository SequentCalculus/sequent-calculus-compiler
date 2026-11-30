//! This module defines invoking destructors of codata types.

use derivative::Derivative;
use miette::SourceSpan;
use printer::tokens::DOT;
use printer::*;

use crate::syntax::*;
use crate::traits::*;
use crate::typing::inference::TypeInference;
use crate::typing::inference::TypeInferenceState;
use crate::typing::inference::VariationalConstraint;
use crate::typing::inference::{TypeVarMapping, World};
use crate::typing::*;

use std::{collections::HashSet, rc::Rc};

/// This struct defines an invocation of a destructor of codata type. It consists of the scrutinee
/// on which to invoke the destructor, the name of the destructor, a list of type arguments
/// instantiating the type parameters of the codata type followed by the destructor's own type
/// parameters, the arguments of the destructor, and after typechecking also of the inferred type.
///
/// Example:
/// `stream.Head[i64]` invokes the destructor `Head` on a `stream` with type argument `i64`.
#[derive(Derivative, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub struct Destructor {
    /// The source location
    #[derivative(PartialEq = "ignore")]
    pub span: SourceSpan,
    /// The term the destructor is invoked on
    pub scrutinee: Rc<Term>,
    /// The destructor name
    pub id: Name,
    /// The type arguments instantiating the type parameters of the codata type, followed by
    /// those instantiating the destructor's own type parameters
    pub type_args: TypeArgs,
    /// The arguments of the destructor
    pub args: Arguments,
    /// Type (inferred) of the term
    pub ty: Option<Ty>,
}

impl OptTyped for Destructor {
    fn get_type(&self) -> Option<Ty> {
        self.ty.clone()
    }
}

impl Print for Destructor {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        let args = if self.args.entries.is_empty() {
            alloc.nil()
        } else {
            self.args.print(cfg, alloc).parens()
        };

        if (matches!(*self.scrutinee, Term::XVar(_))
            || matches!(*self.scrutinee, Term::Call(ref call) if call.args.entries.is_empty()))
            && (self.scrutinee.print_to_string(Some(cfg)).len() <= cfg.indent.cast_unsigned())
        {
            self.scrutinee
                .print(cfg, alloc)
                .append(DOT)
                .append(alloc.dtor(&self.id))
                .append(self.type_args.print(cfg, alloc))
                .append(args.group())
        } else {
            self.scrutinee
                .print(cfg, alloc)
                .append(alloc.line_())
                .append(DOT)
                .append(alloc.dtor(&self.id))
                .append(self.type_args.print(cfg, alloc))
                .append(args.group())
                .nest(cfg.indent)
                .align()
        }
    }
}

impl From<Destructor> for Term {
    fn from(value: Destructor) -> Self {
        Term::Destructor(value)
    }
}

impl TypeInference for Destructor {
    fn collect_constraints(
        &mut self,
        state: &mut TypeInferenceState,
        context: &TypingContext,
        expected_ty: Ty,
    ) -> Result<(), Error> {
        self.ty = Some(expected_ty.clone());

        let (codata_name, type_params, _) = state
            .symbol_table
            .codata_type_of_dtor(&self.id, self.span)?;

        let Some((own_type_params, arg_types, out_type)) =
            state.symbol_table.dtor_templates.get(&self.id).cloned()
        else {
            return Err(Error::Undefined {
                span: Some(self.span),
                name: self.id.clone(),
            });
        };

        // the type arguments are either omitted, or annotated for the type parameters of the codata
        // type, or annotated for those followed by the own type parameters of the destructor
        self.type_args.check(&mut state.symbol_table)?;
        let codata_arity = type_params.bindings.len();
        let own_arity = own_type_params.bindings.len();
        let (codata_type_args, own_type_args) = match self.type_args.args.len() {
            0 => (&[][..], &[][..]),
            len if len == codata_arity => (&self.type_args.args[..], &[][..]),
            len if len == codata_arity + own_arity => self.type_args.args.split_at(codata_arity),
            len => {
                return Err(Error::WrongNumberOfTypeArguments {
                    span: Some(self.span),
                    expected: codata_arity + own_arity,
                    got: len,
                });
            }
        };

        // omitted type arguments are instantiated with fresh type variables, and all of them are
        // kept to insert the inferred types
        let mut instantiation =
            type_params.instantiate(codata_type_args, self.span, &mut state.fresh_names)?;
        let own_instantiation =
            own_type_params.instantiate(own_type_args, self.span, &mut state.fresh_names)?;
        let scrutinee_type = Ty::mk_instance(&codata_name, &type_params, &instantiation, None);
        self.type_args.args = type_params.type_args(&instantiation);
        self.type_args
            .args
            .extend(own_type_params.type_args(&own_instantiation));
        instantiation.extend(own_instantiation);

        // collecting the expected signature of the dtor
        let arg_types = arg_types.subst_ty(&instantiation);
        let out_type = out_type.subst_ty(&instantiation);

        self.scrutinee
            .collect_constraints(state, context, scrutinee_type)?;

        self.args
            .collect_constraints(&arg_types, context, state, self.span)?;

        state
            .constraints
            .push(VariationalConstraint::equal(expected_ty, out_type));

        Ok(())
    }

    fn insert_inferred_types(
        &mut self,
        type_vars: &TypeVarMapping,
        symbol_table: &mut SymbolTable,
        world: &World,
    ) -> Result<(), Error> {
        self.scrutinee
            .insert_inferred_types(type_vars, symbol_table, world)?;

        for ty in &mut self.type_args.args {
            ty.insert_inferred(&Some(self.span), type_vars, symbol_table)?;
        }

        // the own type arguments follow those of the codata type and must fit the polarities of
        // the own type parameters
        let (own_type_params, _, _) = symbol_table.dtor_templates[&self.id].clone();
        let codata_arity = self.type_args.args.len() - own_type_params.bindings.len();
        TypeArgs {
            span: self.type_args.span,
            args: self.type_args.args[codata_arity..].to_vec(),
        }
        .is_instance(&own_type_params, symbol_table)?;

        self.args
            .insert_inferred_types(type_vars, symbol_table, world)?;

        Ty::insert_inferred_annotation(&mut self.ty, self.span, type_vars, symbol_table)
    }
}

impl UsedBinders for Destructor {
    fn used_binders(&self, used: &mut HashSet<Var>) {
        self.scrutinee.used_binders(used);
        self.args.entries.used_binders(used);
    }
}

#[cfg(test)]
mod destructor_tests {
    use printer::Print;

    use crate::parser::fun;
    use crate::syntax::util::dummy_span;
    use crate::syntax::*;
    use crate::test_common::*;
    use crate::typing::Error;
    use crate::typing::inference::TypeInference;
    use crate::typing::inference::TypeInferenceState;
    use crate::typing::inference::VariationalConstraint;

    use std::rc::Rc;
    use std::vec;

    #[test]
    fn inference_lpair_fst() {
        let mut ctx = TypingContext::default();
        ctx.add_var(
            "x",
            Ty::mk_decl("LPair", TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()])),
        );

        let mut term = Destructor {
            span: dummy_span(),
            id: "fst".to_owned(),
            type_args: TypeArgs::mk(vec![]),
            args: vec![].into(),
            scrutinee: Rc::new(XVar::mk("x").into()),
            ty: None,
        };

        let mut state = TypeInferenceState {
            symbol_table: symbol_table_lpair(),
            fresh_names: Default::default(),
            constraints: Default::default(),
            choices: Default::default(),
        };

        term.collect_constraints(&mut state, &ctx, Ty::mk_ty_var("x"))
            .unwrap();

        let scrutinee_type = Ty::mk_decl(
            "LPair",
            TypeArgs::mk(vec![Ty::mk_ty_var("0"), Ty::mk_ty_var("1")]),
        );

        let expected = vec![
            VariationalConstraint::equal(
                scrutinee_type.clone(),
                Ty::mk_decl("LPair", TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()])),
            ),
            VariationalConstraint::equal(Ty::mk_ty_var("x"), Ty::mk_ty_var("0")),
        ];

        let TypeInferenceState {
            constraints: result,
            ..
        } = state;

        assert_eq!(result, expected);
        assert_eq!(term.ty, Some(Ty::mk_ty_var("x")));
    }

    #[test]
    fn inference_lpair_fst_with_type_annotation() {
        let mut ctx = TypingContext::default();
        ctx.add_var(
            "x",
            Ty::mk_decl("LPair", TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()])),
        );

        let mut term = Destructor {
            span: dummy_span(),
            id: "fst".to_owned(),
            type_args: TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()]),
            args: vec![].into(),
            scrutinee: Rc::new(XVar::mk("x").into()),
            ty: None,
        };

        let mut state = TypeInferenceState {
            symbol_table: symbol_table_lpair(),
            fresh_names: Default::default(),
            constraints: Default::default(),
            choices: Default::default(),
        };

        term.collect_constraints(&mut state, &ctx, Ty::mk_ty_var("x"))
            .unwrap();

        let scrutinee_type = Ty::mk_decl("LPair", TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()]));

        let expected = vec![
            VariationalConstraint::equal(
                scrutinee_type.clone(),
                Ty::mk_decl("LPair", TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()])),
            ),
            VariationalConstraint::equal(Ty::mk_ty_var("x"), Ty::mk_i64()),
        ];

        let TypeInferenceState {
            constraints: result,
            ..
        } = state;

        assert_eq!(result, expected);
        assert_eq!(term.ty, Some(Ty::mk_ty_var("x")));
    }

    #[test]
    fn inference_ap() {
        let mut ctx = TypingContext::default();
        ctx.add_var(
            "x",
            Ty::mk_decl("Fun", TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()])),
        );
        ctx.add_covar("a", Ty::mk_i64());

        let mut term = Destructor {
            span: dummy_span(),
            id: "apply".to_owned(),
            type_args: TypeArgs::mk(vec![]),
            args: vec![Lit::mk(1).into(), XVar::mk("a").into()].into(),
            scrutinee: Rc::new(XVar::mk("x").into()),
            ty: None,
        };

        let mut state = TypeInferenceState {
            symbol_table: symbol_table_fun_template(),
            fresh_names: Default::default(),
            constraints: Default::default(),
            choices: Default::default(),
        };

        term.collect_constraints(&mut state, &ctx, Ty::mk_ty_var("x"))
            .unwrap();

        let expected = vec![
            // scrutinee,
            VariationalConstraint::equal(
                Ty::mk_decl(
                    "Fun",
                    TypeArgs::mk(vec![Ty::mk_ty_var("0"), Ty::mk_ty_var("1")]),
                ),
                Ty::mk_decl("Fun", TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()])),
            ),
            // argument 1
            VariationalConstraint::equal(Ty::mk_ty_var("0"), Ty::mk_i64()),
            // argument 2,
            VariationalConstraint::equal(Ty::mk_ty_var("2"), Ty::mk_i64()),
            VariationalConstraint::equal(Ty::mk_ty_var("1"), Ty::mk_i64()),
            //final type constraint
            VariationalConstraint::equal(Ty::mk_ty_var("x"), Ty::mk_ty_var("1")),
        ];

        let TypeInferenceState {
            constraints: result,
            ..
        } = state;

        assert_eq!(result, expected)
    }

    #[test]
    fn inference_dtor_fail() {
        let mut ctx = TypingContext::default();
        ctx.add_var("x", Ty::mk_decl("Stream", TypeArgs::mk(vec![Ty::mk_i64()])));

        let mut state = TypeInferenceState {
            symbol_table: Default::default(),
            fresh_names: Default::default(),
            constraints: Default::default(),
            choices: Default::default(),
        };

        let result = Destructor {
            span: dummy_span(),
            id: "head".to_owned(),
            type_args: TypeArgs::mk(vec![Ty::mk_i64()]),
            args: vec![].into(),
            scrutinee: Rc::new(XVar::mk("x").into()),
            ty: None,
        }
        .collect_constraints(&mut state, &ctx, Ty::mk_ty_var("x"));

        assert!(result.is_err())
    }

    /// "x.head"
    fn example_1() -> Destructor {
        Destructor {
            span: dummy_span(),
            id: "head".to_owned(),
            type_args: TypeArgs::mk(vec![Ty::mk_i64()]),
            scrutinee: Rc::new(XVar::mk("x").into()),
            args: vec![].into(),
            ty: None,
        }
    }

    /// "x.head.head"
    fn example_2() -> Destructor {
        Destructor {
            span: dummy_span(),
            id: "head".to_owned(),
            type_args: TypeArgs::mk(vec![Ty::mk_i64()]),
            scrutinee: Rc::new(example_1().into()),
            args: vec![].into(),
            ty: None,
        }
    }

    #[test]
    fn display_1() {
        assert_eq!(
            example_1().print_to_string(Default::default()),
            "x.head[i64]"
        )
    }

    #[test]
    fn display_2() {
        assert_eq!(
            example_2().print_to_string(Default::default()),
            "x.head[i64]\n    .head[i64]"
        )
    }

    #[test]
    fn display_3() {
        let dest = Destructor {
            span: dummy_span(),
            id: "fst".to_owned(),
            type_args: TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()]),
            scrutinee: Rc::new(XVar::mk("x").into()),
            args: vec![XVar::mk("y").into(), XVar::mk("z").into()].into(),
            ty: None,
        };
        let result = dest.print_to_string(Default::default());
        let expected = "x.fst[i64, i64](y, z)".to_owned();
        assert_eq!(result, expected)
    }

    #[test]
    fn parse_1() {
        let parser = fun::TermParser::new();
        assert_eq!(parser.parse("x.head[i64]"), Ok(example_1().into()));
    }

    #[test]
    fn parse_2() {
        let parser = fun::TermParser::new();
        assert_eq!(
            parser.parse("x.head[i64].head[i64]"),
            Ok(example_2().into())
        );
    }

    const CONST: &str = "codata Const[A] { run[B+](x: B): A }";

    /// This function infers the types of a destructor term with the declarations `CONST`, in a
    /// context where `c` is a `Const[i64]`.
    fn infer_dtor(term: &str) -> Result<Destructor, Error> {
        let mut ctx = TypingContext::default();
        ctx.add_var("c", Ty::mk_decl("Const", TypeArgs::mk(vec![Ty::mk_i64()])));
        match test_util::infer_term_with_declarations(CONST, term, &ctx)? {
            Term::Destructor(dtor) => Ok(dtor),
            term => panic!("expected a destructor, got {term:?}"),
        }
    }

    #[test]
    fn inference_universal_dtor_with_all_type_args() {
        let dtor = infer_dtor("c.run[i64, i64](5)").unwrap();
        assert_eq!(dtor.type_args.args, vec![Ty::mk_i64(), Ty::mk_i64()]);
        assert_eq!(dtor.ty, Some(Ty::mk_i64()));
    }

    #[test]
    fn inference_universal_dtor_with_codata_type_args() {
        let dtor = infer_dtor("c.run[i64](5)").unwrap();
        assert_eq!(dtor.type_args.args, vec![Ty::mk_i64(), Ty::mk_i64()]);
    }

    #[test]
    fn inference_universal_dtor_infers_type_args() {
        let dtor = infer_dtor("c.run(5)").unwrap();
        assert_eq!(dtor.type_args.args, vec![Ty::mk_i64(), Ty::mk_i64()]);
    }

    #[test]
    fn inference_universal_dtor_wrong_arity() {
        let result = infer_dtor("c.run[i64, i64, i64](5)");
        assert!(matches!(
            result,
            Err(Error::WrongNumberOfTypeArguments { .. })
        ));
    }
}

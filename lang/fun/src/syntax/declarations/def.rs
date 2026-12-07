//! This module contains the definition of top-level functions.

use derivative::Derivative;
use miette::SourceSpan;
use printer::tokens::{COLON, DEF};
use printer::*;

use crate::syntax::*;
use crate::typing::inference::{TypeInference, TypeInferenceState};
use crate::typing::inference::{TypeVarMapping, World};
use crate::typing::*;

/// This struct defines top-level function definitions. A top-level function consists of a name,
/// optional type parameters, a typing context defining the parameters, a return type, and the body
/// term. Several top-level functions with the same name are overloads of this name.
///
/// Examples:
/// ```text
/// def fac(n: i64): i64 { if n == 0 { 1 } else { n * fac(n - 1) } }
/// def id[A+](x: A): A { x }
/// ```
/// The top-level function named `fac` has a single (producer) parameter of type `i64` and returns
/// an `i64`. Its body is contained within `{...}`
#[derive(Derivative, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub struct Def {
    /// The Source Location
    #[derivative(PartialEq = "ignore")]
    pub span: SourceSpan,
    /// The name of the definition
    pub name: Name,
    /// The type parameters
    pub type_params: TypeParams,
    /// The parameters
    pub context: TypingContext,
    /// The return type
    pub ret_ty: Ty,
    /// The body term
    pub body: Term,
}

impl Def {
    /// This function brings the type parameters of the definition into scope as rigid types. It
    /// returns the names it inserted, which [`Def::pop_type_param_scope`] removes again.
    fn push_type_param_scope(&self, symbol_table: &mut SymbolTable) -> Vec<Name> {
        let mut inserted = vec![];
        for param in &self.type_params.bindings {
            symbol_table.type_templates.insert(
                param.name.clone(),
                (
                    param
                        .polarity
                        .expect("the parser enforces a polarity on definition type parameters"),
                    TypeParams::default(),
                    vec![],
                ),
            );
            inserted.push(param.name.clone());
        }
        inserted
    }

    /// This function removes the type parameters of a definition from scope again.
    fn pop_type_param_scope(inserted: &[Name], symbol_table: &mut SymbolTable) {
        for param in inserted {
            symbol_table.type_templates.remove(param);
            symbol_table.types.remove(param);
        }
    }

    /// This function checks the signature and collects the constraints for the body. The type
    /// parameters are rigid in the signature and the body.
    pub fn collect_constraints(&mut self, state: &mut TypeInferenceState) -> Result<(), Error> {
        self.type_params.no_dups(&self.name)?;
        self.context.no_dups(&self.name)?;

        let inserted = self.push_type_param_scope(&mut state.symbol_table);

        self.ret_ty
            .check(&Some(self.span), &mut state.symbol_table)?;
        self.context.check(&mut state.symbol_table)?;
        self.body
            .collect_constraints(state, &self.context, self.ret_ty.clone())?;

        Self::pop_type_param_scope(&inserted, &mut state.symbol_table);
        Ok(())
    }

    /// This function inserts the inferred types into the body.
    pub fn insert_inferred_types(
        &mut self,
        type_vars: &TypeVarMapping,
        symbol_table: &mut SymbolTable,
        world: &World,
    ) -> Result<(), Error> {
        let inserted = self.push_type_param_scope(symbol_table);

        self.body
            .insert_inferred_types(type_vars, symbol_table, world)?;

        Self::pop_type_param_scope(&inserted, symbol_table);
        Ok(())
    }
}

impl Print for Def {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        let head = alloc
            .keyword(DEF)
            .append(alloc.space())
            .append(self.name.print(cfg, alloc))
            .append(self.type_params.print(cfg, alloc))
            .append(self.context.print(cfg, alloc).parens())
            .append(COLON)
            .append(alloc.space())
            .append(self.ret_ty.print(cfg, alloc))
            .append(alloc.space());

        let body = alloc
            .hardline()
            .append(self.body.print(cfg, alloc).group())
            .nest(cfg.indent)
            .append(alloc.hardline())
            .braces_anno();

        head.group().append(body)
    }
}

impl From<Def> for Declaration {
    fn from(value: Def) -> Self {
        Declaration::Def(value)
    }
}

#[cfg(test)]
mod def_tests {
    use printer::Print;

    use crate::{
        parser::fun,
        syntax::{
            Chirality, Polarity, TypeArgs, TypeParams, XVar,
            context::{ContextBinding, TypingContext},
            program::Program,
            terms::{Lit, Term},
            types::Ty,
            util::dummy_span,
        },
    };

    use super::Def;

    /// A definition with no arguments.
    fn simple_def() -> Def {
        Def {
            span: dummy_span(),
            name: "x".to_string(),
            type_params: TypeParams::default(),
            context: TypingContext {
                span: None,
                bindings: vec![],
            },
            body: Term::Lit(Lit::mk(4)),
            ret_ty: Ty::mk_i64(),
        }
    }

    fn id_def() -> Def {
        Def {
            span: dummy_span(),
            name: "id".to_string(),
            type_params: TypeParams::mk(&[("A", Polarity::Data)]),
            context: TypingContext {
                span: None,
                bindings: vec![ContextBinding {
                    var: "x".to_string(),
                    chi: Chirality::Prd,
                    ty: Ty::mk_decl("A", TypeArgs::default()),
                }],
            },
            body: Term::XVar(XVar::mk("x")),
            ret_ty: Ty::mk_decl("A", TypeArgs::default()),
        }
    }

    #[test]
    fn display_simple() {
        assert_eq!(
            simple_def().print_to_string(Default::default()),
            "def x(): i64 {\n    4\n}".to_string()
        )
    }

    #[test]
    fn display_id() {
        assert_eq!(
            id_def().print_to_string(Default::default()),
            "def id[A+](x: A): A {\n    x\n}".to_string()
        )
    }

    #[test]
    fn parse_simple() {
        let parser = fun::ProgParser::new();
        let module = Program {
            declarations: vec![simple_def().into()],
        };
        assert_eq!(parser.parse("def x(): i64 { 4 }"), Ok(module));
    }

    #[test]
    fn parse_poly_def() {
        let parser = fun::ProgParser::new();
        let module = Program {
            declarations: vec![id_def().into()],
        };
        println!("{}", id_def().print_to_string(None));
        assert_eq!(parser.parse("def id[A+](x: A): A { x }"), Ok(module));
    }

    #[test]
    fn poly_def_body_mismatch_fails() {
        let parser = fun::ProgParser::new();
        let result = parser.parse("def bad[A+](): A { 4 }").unwrap().check();
        assert!(result.is_err());
    }
}

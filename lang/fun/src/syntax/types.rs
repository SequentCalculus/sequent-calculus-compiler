//! This module defines types in Fun.

use derivative::Derivative;
use miette::SourceSpan;
use printer::tokens::I64;
use printer::*;

use crate::parser::util::ToMiette;
use crate::syntax::*;
use crate::typing::inference::TypeVarMapping;
use crate::typing::*;

use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt;

/// This enum encodes the monomorphic types of AxCut. They are either integers, or instances of
/// user-declared type templates, or, during typechecking, type parameters standing for a
/// monomorphic type. They are never type templates and after typechecking also cannot be type
/// parameters anymore since then all of them are instantiated.
#[derive(Derivative, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub enum Ty {
    /// Signed 64-bit integer.
    I64 {
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
    },
    /// Monomorphic instance of user-declared (data or codata) type template, or the name of a type
    /// parameter.
    Decl {
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// For an instance this is the name of the template corresponding to this instance, for a
        /// type parameter it is just its name.
        name: Name,
        /// For an instance these are the type arguments for the type parameters of the
        /// corresponding template, for a type parameter this is empty.
        type_args: TypeArgs,
    },
    /// A Type Variable used for type inference.
    /// Should only be used until type inference, and not occur after that
    TypeVar {
        /// the optional SourceSpan, if it is part of (Co-)Data defintion
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        name: Name,
    },
}

impl Ty {
    /// This function checks the well-formedness of a type during typechecking. For a user-declared
    /// type it creates a monomorphic instance of the corresponding template if necessary. The type
    /// must not be a type parameter or type variable.
    pub fn check(
        &self,
        span: &Option<SourceSpan>,
        symbol_table: &mut SymbolTable,
    ) -> Result<(), Error> {
        match self {
            Ty::I64 { .. } => Ok(()),
            Ty::Decl {
                name, type_args, ..
            } => {
                if type_args.args.is_empty() && symbol_table.abstract_type_vars.contains_key(name) {
                    return Ok(());
                }

                let instance_name = name.clone() + &type_args.print_to_string(None);
                match symbol_table.types.get(&instance_name) {
                    Some(_) => Ok(()),
                    None => match symbol_table.type_templates.get(name) {
                        None => Err(Error::Undefined {
                            span: span.to_miette(),
                            name: name.clone(),
                        }),
                        Some((pol, type_params, xtors)) => create_instance(
                            *span,
                            instance_name,
                            type_args,
                            *pol,
                            type_params.clone(),
                            xtors.clone(),
                            symbol_table,
                        ),
                    },
                }
            }
            // `insert_inferred` reports remaining type variables before checking
            Ty::TypeVar { name, .. } => {
                panic!("The type variable {name} was encountered while checking a type.");
            }
        }
    }

    /// This function checks the well-formedness of a type within a type template during
    /// typechecking. For a user-declared type this means that a template with its name must exist
    /// or it must be one of the type parameters of the template.
    /// - `symbol_table` is the symbol table during typechecking.
    /// - `type_params` is the list of type parameters of the template.
    pub fn check_template(
        &self,
        span: Option<SourceSpan>,
        symbol_table: &SymbolTable,
        type_params: &TypeContext,
    ) -> Result<(), Error> {
        match self {
            Ty::I64 { .. } => Ok(()),
            Ty::Decl { name, .. } => match symbol_table.type_templates.get(name) {
                Some(_) => Ok(()),
                None => {
                    if type_params.bindings.contains(name) {
                        Ok(())
                    } else {
                        Err(Error::Undefined {
                            span,
                            name: name.clone(),
                        })
                    }
                }
            },
            Ty::TypeVar { .. } => Ok(()),
        }
    }

    /// This function determines the [`Polarity`] of a type, i.e. whether it behaves as a
    /// data/positive (CBV) or codata/negative (CBN) type. `I64` is always positive.
    /// For a type parameter this is its declared polarity (looked up in
    /// `symbol_table.abstract_type_vars`), for a user-declared type template or instance it is
    /// the polarity declared on the corresponding `data`/`codata` template.
    pub fn polarity(&self, symbol_table: &SymbolTable) -> Result<Polarity, Error> {
        match self {
            Ty::I64 { .. } => Ok(Polarity::Data),
            Ty::Decl {
                span,
                name,
                type_args,
            } => {
                if type_args.args.is_empty()
                    && let Some(polarity) = symbol_table.abstract_type_vars.get(name)
                {
                    return Ok(*polarity);
                }

                symbol_table
                    .type_templates
                    .get(name)
                    .map(|(pol, _, _)| *pol)
                    .ok_or_else(|| Error::Undefined {
                        span: span.to_miette(),
                        name: name.clone(),
                    })
            }
            // polarities are only checked after inserting the inferred types
            Ty::TypeVar { name, .. } => {
                panic!("The type variable {name} was encountered while determining a polarity.");
            }
        }
    }

    /// This function creates an i64 type with no defined source location.
    pub fn mk_i64() -> Self {
        Ty::I64 { span: None }
    }

    /// This function creates a monomorphic user-defined type with no source location.
    /// - `name` is the name of the type.
    /// - `type_args` are the type arguments for the type parameters of the corresponding template.
    pub fn mk_decl(name: &str, type_args: TypeArgs) -> Self {
        Ty::Decl {
            span: None,
            name: name.to_string(),
            type_args,
        }
    }

    /// This function creates the instance of a type template for an instantiation of its type
    /// parameters (see [`TypeParams::instantiate`]).
    pub fn mk_instance(
        name: &str,
        type_params: &TypeParams,
        instantiation: &TypeVarMapping,
        span: Option<SourceSpan>,
    ) -> Self {
        Ty::Decl {
            span,
            name: name.to_string(),
            type_args: TypeArgs {
                span,
                args: type_params.type_args(instantiation),
            },
        }
    }

    /// This function inserts the inferred types for the type variables in this type and checks
    /// the result, which creates the monomorphic instances of the types it contains. If a type
    /// variable without an inferred type remains, the type cannot be inferred.
    pub fn insert_inferred(
        &mut self,
        span: &Option<SourceSpan>,
        type_vars: &TypeVarMapping,
        symbol_table: &mut SymbolTable,
    ) -> Result<(), Error> {
        self.subst_type_vars(type_vars);
        if !self.type_var_names().is_empty() {
            return Err(Error::CannotInferType { span: *span });
        }
        // written types are checked when collecting the constraints, so a type parameter out of
        // scope must have been inferred from a clause binding it, outside of which it is used
        if let Some(name) = self.type_param_out_of_scope(symbol_table) {
            return Err(Error::EscapingTypeParameter { span: *span, name });
        }
        self.check(span, symbol_table)
    }

    /// This function returns the name of a type parameter in this type that is not in scope, i.e.,
    /// a type without type arguments that is neither a type template nor a rigid type variable.
    fn type_param_out_of_scope(&self, symbol_table: &SymbolTable) -> Option<Name> {
        match self {
            Ty::Decl {
                name, type_args, ..
            } if type_args.args.is_empty() => (!symbol_table.type_templates.contains_key(name)
                && !symbol_table.abstract_type_vars.contains_key(name))
            .then(|| name.clone()),
            Ty::Decl { type_args, .. } => type_args
                .args
                .iter()
                .find_map(|arg| arg.type_param_out_of_scope(symbol_table)),
            Ty::I64 { .. } | Ty::TypeVar { .. } => None,
        }
    }

    /// This function inserts the inferred types into the type annotation of a term (see
    /// [`Ty::insert_inferred`]). Collecting constraints sets the annotation of every term, so the
    /// annotation must be present.
    pub fn insert_inferred_annotation(
        annotation: &mut Option<Ty>,
        span: SourceSpan,
        type_vars: &TypeVarMapping,
        symbol_table: &mut SymbolTable,
    ) -> Result<(), Error> {
        match annotation {
            Some(ty) => ty.insert_inferred(&Some(span), type_vars, symbol_table),
            None => panic!("The type of the term at {span:?} is not set after type inference"),
        }
    }

    /// This function creates a type variable, without a span
    /// - `name` is the variable name
    ///
    /// To create a type variable with a span use the direct Struct constructor
    pub fn mk_ty_var(name: &str) -> Self {
        Ty::TypeVar {
            span: None,
            name: name.to_string(),
        }
    }

    /// This function collects the names of all user-declared types referenced by this type
    /// (including nested type arguments, e.g. `Foo` in `List[Foo]`), skipping names bound as
    /// type parameters in `bound`.
    pub fn collect_referenced_types(&self, bound: &HashSet<Name>, out: &mut HashSet<Name>) {
        if let Ty::Decl {
            name, type_args, ..
        } = self
        {
            if !bound.contains(name) {
                out.insert(name.clone());
            }
            for arg in &type_args.args {
                arg.collect_referenced_types(bound, out);
            }
        }
    }

    /// This function substitutes type parameters with types inside a given type. Type variables
    /// are not changed.
    /// - `mappings` contains the substitutions to perform.
    pub fn subst_ty(self, mappings: &HashMap<Name, Ty>) -> Ty {
        match self {
            Ty::I64 { .. } => self,
            Ty::Decl {
                span,
                name,
                type_args,
            } => match mappings.get(&name) {
                Some(ty) => ty.clone(),
                None => Ty::Decl {
                    span,
                    name,
                    type_args: TypeArgs {
                        span: type_args.span,
                        args: type_args
                            .args
                            .into_iter()
                            .map(|ty| ty.subst_ty(mappings))
                            .collect(),
                    },
                },
            },
            Ty::TypeVar { .. } => self,
        }
    }

    /// This function substitutes type variables with types from the mapping in-place.
    /// If no type is found for a type variable it is not changed
    /// - `mappings` contains the substitions to perform
    pub fn subst_type_vars(&mut self, mappings: &HashMap<Name, Ty>) {
        match self {
            Ty::I64 { .. } => {}
            Ty::Decl { type_args, .. } => {
                for ty in &mut type_args.args {
                    ty.subst_type_vars(mappings);
                }
            }
            Ty::TypeVar { name, .. } => {
                if let Some(new_ty) = mappings.get(name) {
                    *self = new_ty.clone();
                }
            }
        }
    }

    /// This function collects all type variable names in a type
    pub fn type_var_names(&self) -> Vec<Name> {
        match self {
            Ty::I64 { .. } => vec![],
            Ty::Decl { type_args, .. } => type_args.args.iter().fold(Vec::new(), |mut list, ty| {
                list.append(&mut ty.type_var_names());
                list
            }),
            Ty::TypeVar { name, .. } => vec![name.to_string()],
        }
    }

    /// This function returns the source location of the type.
    pub fn span(&self) -> Option<SourceSpan> {
        match self {
            Ty::I64 { span } => *span,
            Ty::Decl { span, .. } => *span,
            Ty::TypeVar { span, .. } => *span,
        }
    }
}

/// This function creates a monomorphic instance of a type template and inserts it into the symbol
/// table.
/// - `span` is the source location of the instance.
/// - `instance_name` is the name of the instance.
/// - `type_args` is the list of type arguments for the instance.
/// - `pol` is the polarity of the instance, i.e., whether it is a data or codata type.
/// - `type_params` is the list of type parameters of the template from which the instance is
///   created.
/// - `xtors` is the list of xtor names of the template.
/// - `symbol_table` is the symbol table during typechecking.
///
/// The xtor names of the instance are appended with the type arguments (as in the instance name)
/// when inserted into the symbol table. This is only necessary during typechecking and will be
/// removed for the final instances.
///
/// Example:
/// ```text
/// data List[A] { Nil, Cons(x: A, xs: List[A]) }
/// let l: List[i64] = Cons(1, Nil); ...
/// ```
/// `List` is polymorphic in `A` and is used here with `A = i64`. The created instance will thus be
/// ```text
/// data List[i64] { Nil, Cons(x: i64, xs: List[i64]) }
/// ```
fn create_instance(
    span: Option<SourceSpan>,
    instance_name: String,
    type_args: &TypeArgs,
    pol: Polarity,
    type_params: TypeParams,
    xtors: Vec<Name>,
    symbol_table: &mut SymbolTable,
) -> Result<(), Error> {
    type_args.is_instance(&type_params, symbol_table)?;
    let mappings: HashMap<Name, Ty> = type_params
        .names()
        .into_iter()
        .zip(type_args.args.clone())
        .collect();

    let xtor_names: Vec<(Name, Name)> = xtors
        .clone()
        .into_iter()
        .zip(
            xtors
                .clone()
                .into_iter()
                .map(|xtor| xtor + &type_args.print_to_string(None)),
        )
        .collect();

    // insert xtor instances
    match pol {
        Polarity::Data => {
            for (base_name, full_name) in &xtor_names {
                let Some((ctor_type_args, args_template)) =
                    symbol_table.ctor_templates.get(base_name)
                else {
                    return Err(Error::Undefined {
                        span,
                        name: base_name.clone(),
                    });
                };
                symbol_table.ctors.insert(
                    full_name.clone(),
                    (
                        ctor_type_args.clone(),
                        args_template.clone().subst_ty(&mappings),
                    ),
                );
            }
        }
        Polarity::Codata => {
            for (base_name, full_name) in &xtor_names {
                let Some((dtor_type_args, args_template, cont_ty_template)) =
                    symbol_table.dtor_templates.get(base_name)
                else {
                    return Err(Error::Undefined {
                        span: span.to_miette(),
                        name: base_name.clone(),
                    });
                };
                symbol_table.dtors.insert(
                    full_name.clone(),
                    (
                        dtor_type_args.clone(),
                        args_template.clone().subst_ty(&mappings),
                        cont_ty_template.clone().subst_ty(&mappings),
                    ),
                );
            }
        }
    }

    symbol_table
        .types
        .insert(instance_name, (pol, type_args.clone(), xtors));
    Ok(())
}

impl Print for Ty {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        match self {
            Ty::I64 { .. } => alloc.typ(I64),
            // the name of an instance is the name of the template with the type arguments appended
            Ty::Decl {
                name, type_args, ..
            } => alloc.typ(name).append(type_args.print(cfg, alloc)),
            Ty::TypeVar { name, .. } => alloc.typ(name),
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Ty::I64 { .. } => write!(f, "I64"),
            Ty::Decl {
                name, type_args, ..
            } => write!(f, "{}[{}]", name, type_args.print_to_string(None)),
            Ty::TypeVar { name, .. } => {
                write!(f, "TypeVar:{}", name)
            }
        }
    }
}

/// This struct defines a list of monomorphic type arguments.
#[derive(Derivative, Default, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub struct TypeArgs {
    /// The source location
    #[derivative(PartialEq = "ignore")]
    pub span: Option<SourceSpan>,
    /// The type arguments
    pub args: Vec<Ty>,
}

impl TypeArgs {
    /// This function checks whether the type arguments form a valid instance for a list of type
    /// parameters, i.e. that the arity matches and that each argument's [`Polarity`] matches the
    /// declared polarity of the corresponding type parameter.
    /// - `template` is the list of type parameters.
    /// - `symbol_table` is the symbol table during typechecking.
    pub fn is_instance(
        &self,
        template: &TypeParams,
        symbol_table: &mut SymbolTable,
    ) -> Result<(), Error> {
        if self.args.len() != template.bindings.len() {
            return Err(Error::WrongNumberOfTypeArguments {
                span: self.span.to_miette(),
                expected: template.bindings.len(),
                got: self.args.len(),
            });
        }
        for (typ, param) in self.args.iter().zip(&template.bindings) {
            typ.check(&self.span, symbol_table)?;
            // A parameter without a declared polarity accepts arguments of either polarity
            if let Some(expected) = param.polarity {
                let got = typ.polarity(symbol_table)?;
                if got != expected {
                    return Err(Error::PolarityMismatch {
                        span: self.span.to_miette(),
                        param: param.name.clone(),
                        expected,
                        got,
                    });
                }
            }
        }
        Ok(())
    }

    /// This function checks the well-formedness of all type arguments (see [`Ty::check`]).
    pub fn check(&self, symbol_table: &mut SymbolTable) -> Result<(), Error> {
        for ty in &self.args {
            ty.check(&self.span, symbol_table)?;
        }
        Ok(())
    }

    /// This function creates type arguments with undefined source location from a given list of
    /// monomorphic types.
    pub fn mk(args: Vec<Ty>) -> Self {
        TypeArgs { span: None, args }
    }
}

impl Print for TypeArgs {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        let sep = if cfg.allow_linebreaks {
            alloc.line_()
        } else {
            alloc.nil()
        };

        if self.args.is_empty() {
            alloc.nil()
        } else {
            sep.clone()
                .append(self.args.print(cfg, alloc))
                .nest(cfg.indent)
                .append(sep)
                .brackets()
                .group()
        }
    }
}

#[cfg(test)]
mod type_tests {
    use std::collections::HashMap;

    use printer::Print;

    use crate::syntax::{Name, TypeArgs};

    use super::Ty;

    #[test]
    fn display_i64() {
        assert_eq!(Ty::mk_i64().print_to_string(None), "i64".to_owned())
    }

    fn test_mapping() -> HashMap<Name, Ty> {
        let mut mapping = HashMap::new();
        mapping.insert(
            "x".to_owned(),
            Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_ty_var("A")])),
        );
        mapping.insert("y".to_owned(), Ty::mk_i64());
        mapping.insert("other var".to_owned(), Ty::mk_ty_var("y"));

        return mapping;
    }

    #[test]
    fn subst_type_vars_i64() {
        let mut test_ty = Ty::mk_i64();

        test_ty.subst_type_vars(&test_mapping());

        assert_eq!(test_ty, Ty::mk_i64())
    }

    #[test]
    fn subst_type_vars_simple_var() {
        let mut test_ty = Ty::mk_ty_var("y");

        test_ty.subst_type_vars(&test_mapping());

        assert_eq!(test_ty, Ty::mk_i64())
    }

    #[test]
    fn subst_type_vars_complex_type() {
        let mut test_ty = Ty::mk_decl(
            "LPair",
            TypeArgs::mk(vec![Ty::mk_ty_var("y"), Ty::mk_ty_var("other var")]),
        );

        test_ty.subst_type_vars(&test_mapping());

        assert_eq!(
            test_ty,
            Ty::mk_decl(
                "LPair",
                TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_ty_var("y")])
            )
        )
    }

    #[test]
    fn type_var_names_test_simple() {
        let test_ty = Ty::mk_ty_var("x");

        let result = test_ty.type_var_names();

        let expected = vec!["x".to_string()];

        assert_eq!(result, expected);
    }

    #[test]
    fn type_var_names_test_complex() {
        let test_ty = Ty::mk_decl(
            "Fun",
            TypeArgs::mk(vec![
                Ty::mk_ty_var("x"),
                Ty::mk_i64(),
                Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_ty_var("y")])),
            ]),
        );

        let result = test_ty.type_var_names();

        let expected = vec!["x".to_string(), "y".to_string()];

        assert_eq!(result, expected);
    }

    #[test]
    fn i64_polarity_is_data() {
        let symbol_table = crate::typing::symbol_table::SymbolTable::default();
        assert_eq!(
            Ty::mk_i64().polarity(&symbol_table).unwrap(),
            crate::syntax::declarations::Polarity::Data
        );
    }

    #[test]
    fn declared_template_polarity_is_looked_up() {
        use crate::test_common::{symbol_table_list, symbol_table_stream_template};

        let data_symbol_table = symbol_table_list();
        assert_eq!(
            Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_i64()]))
                .polarity(&data_symbol_table)
                .unwrap(),
            crate::syntax::declarations::Polarity::Data
        );

        let codata_symbol_table = symbol_table_stream_template();
        assert_eq!(
            Ty::mk_decl("Stream", TypeArgs::mk(vec![Ty::mk_i64()]))
                .polarity(&codata_symbol_table)
                .unwrap(),
            crate::syntax::declarations::Polarity::Codata
        );
    }

    #[test]
    fn is_instance_accepts_matching_polarity() {
        use crate::syntax::declarations::Polarity;
        use crate::syntax::type_params::TypeParams;

        let mut symbol_table = crate::typing::symbol_table::SymbolTable::default();
        let template = TypeParams::mk(&[("A", Polarity::Data)]);
        let args = TypeArgs::mk(vec![Ty::mk_i64()]);
        assert!(args.is_instance(&template, &mut symbol_table).is_ok());
    }

    #[test]
    fn is_instance_rejects_mismatched_polarity() {
        use crate::syntax::declarations::Polarity;
        use crate::syntax::type_params::TypeParams;

        let mut symbol_table = crate::typing::symbol_table::SymbolTable::default();
        let template = TypeParams::mk(&[("A", Polarity::Codata)]);
        let args = TypeArgs::mk(vec![Ty::mk_i64()]);
        let result = args.is_instance(&template, &mut symbol_table);
        assert!(matches!(
            result,
            Err(crate::typing::errors::Error::PolarityMismatch { .. })
        ));
    }

    #[test]
    fn is_instance_rejects_data_argument_for_codata_param() {
        use crate::syntax::declarations::Polarity;
        use crate::syntax::type_params::TypeParams;
        use crate::test_common::symbol_table_stream;

        let mut symbol_table = symbol_table_stream();
        let template = TypeParams::mk(&[("A", Polarity::Data)]);
        let args = TypeArgs::mk(vec![Ty::mk_decl(
            "Stream",
            TypeArgs::mk(vec![Ty::mk_i64()]),
        )]);
        let result = args.is_instance(&template, &mut symbol_table);
        assert!(matches!(
            result,
            Err(crate::typing::errors::Error::PolarityMismatch { .. })
        ));
    }
}

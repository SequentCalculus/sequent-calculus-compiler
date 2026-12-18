//! Type checking and annotation of Fun copattern observation paths.
//!
//! Destructor arguments reuse pattern checking.
//! Each observation determines the input type of the remaining path.

use crate::syntax::copatterns::Copattern;
use crate::syntax::*;
use crate::typing::SymbolTable;
use crate::typing::patterns::check_patterns;
use crate::typing::*;

use printer::Print;

/// Checks a comatch clause head against its expected input codata type.
///
/// Returns the annotated path, its introduced bindings in path order
/// and the type expected for the clause body.
/// Each node is annotated with its input type.
///
/// A final destructor determines the body type from its return type.
/// Further observations continue from that return type.
/// A wildcard introduces no bindings and uses the input type as its body type.
/// Rejects duplicate binder names across the entire path.
pub fn check_copattern(
    copattern: Copattern,
    expected_ty: &Ty,
    symbol_table: &mut SymbolTable,
) -> Result<(Copattern, TypingContext, Ty), Error> {
    match copattern {
        Copattern::Destructor {
            span,
            name,
            args,
            ty,
        } => {
            expected_ty.check(&Some(span), symbol_table)?;

            if let Some(destructor_ty) = &ty {
                check_equality(&span, symbol_table, expected_ty, destructor_ty)?;
            }

            let type_args = match expected_ty {
                Ty::Decl { type_args, .. } => type_args,
                Ty::I64 { .. } => {
                    return Err(Error::Mismatch {
                        span,
                        expected: "codata type for destructor pattern".to_string(),
                        got: expected_ty.print_to_string(None),
                    });
                }
            };

            // Instantiated destructor signatures are indexed by name and type arguments.
            let destructor_key = name.clone() + &type_args.print_to_string(None);
            match symbol_table.dtors.get(&destructor_key) {
                Some(types) => {
                    // Own the argument context and return type before further mutable checks.
                    let (destructor_context, return_ty) = types.clone();
                    // Verify that the destructor belongs to the expected input codata type.
                    let ty = symbol_table.lookup_ty_for_dtor(&span, &destructor_key)?;
                    check_equality(&span, symbol_table, expected_ty, &ty)?;

                    let (annotated_args, delta) =
                        check_patterns(args, &destructor_context, span, symbol_table)?;

                    let destructor = Copattern::Destructor {
                        span,
                        name,
                        args: annotated_args,
                        ty: Some(expected_ty.clone()),
                    };

                    // The clause body supplies the result of this final observation.
                    Ok((destructor, delta, return_ty))
                }
                None => Err(Error::Undefined {
                    span: Some(span),
                    name,
                }),
            }
        }
        Copattern::ObservationPath {
            span,
            name,
            args,
            path,
            ty,
        } => {
            expected_ty.check(&Some(span), symbol_table)?;

            if let Some(destructor_ty) = &ty {
                check_equality(&span, symbol_table, expected_ty, destructor_ty)?;
            }

            let type_args = match expected_ty {
                Ty::Decl { type_args, .. } => type_args,
                Ty::I64 { .. } => {
                    return Err(Error::Mismatch {
                        span,
                        expected: "codata type for destructor pattern".to_string(),
                        got: expected_ty.print_to_string(None),
                    });
                }
            };

            // Instantiated destructor signatures are indexed by name and type arguments.
            let destructor_key = name.clone() + &type_args.print_to_string(None);
            match symbol_table.dtors.get(&destructor_key) {
                Some(types) => {
                    // Own the argument context and return type before further mutable checks.
                    let (destructor_context, return_ty) = types.clone();
                    // Verify that the destructor belongs to the expected input codata type.
                    let ty = symbol_table.lookup_ty_for_dtor(&span, &destructor_key)?;
                    check_equality(&span, symbol_table, expected_ty, &ty)?;

                    let (annotated_args, mut delta) =
                        check_patterns(args, &destructor_context, span, symbol_table)?;

                    // Check the remaining observations against this destructor's return type.
                    let (annotated_path, path_delta, body_ty) =
                        check_copattern(*path, &return_ty, symbol_table)?;

                    // Combine bindings in path order and reject names repeated between observations.
                    for binding in path_delta.bindings {
                        if delta
                            .bindings
                            .iter()
                            .any(|collected| collected.var == binding.var)
                        {
                            return Err(Error::DefinedMultipleTimes {
                                span: Some(span),
                                name: binding.var,
                            });
                        } else {
                            delta.bindings.push(binding);
                        }
                    }

                    // Preserve this node's input type - body_ty comes from the final observation.
                    let obs_path = Copattern::ObservationPath {
                        span,
                        name,
                        args: annotated_args,
                        path: Box::new(annotated_path),
                        ty: Some(expected_ty.clone()),
                    };

                    Ok((obs_path, delta, body_ty))
                }
                None => Err(Error::Undefined {
                    span: Some(span),
                    name,
                }),
            }
        }
        // A wildcard introduces no bindings and requires a body of the input codata type.
        Copattern::Wildcard { span, ty } => {
            expected_ty.check(&Some(span), symbol_table)?;

            if let Some(wild_ty) = &ty {
                check_equality(&span, symbol_table, expected_ty, wild_ty)?;
            }

            let wildcard = Copattern::Wildcard {
                span,
                ty: Some(expected_ty.clone()),
            };

            Ok((wildcard, TypingContext::default(), expected_ty.clone()))
        }
    }
}

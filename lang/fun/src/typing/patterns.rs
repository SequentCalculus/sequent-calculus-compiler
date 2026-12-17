//! Type checking and annotation of nested Fun patterns.
//!
//! Expected types and chiralities come from the surrounding position.
//! Pattern checking returns the annotated syntax and its introduced bindings.

use crate::syntax::context::ContextBinding;
use crate::syntax::patterns::Pattern;
use crate::syntax::patterns::PatternVec;
use crate::syntax::*;
use crate::typing::SymbolTable;
use crate::typing::*;

use miette::SourceSpan;
use printer::Print;

/// Checks and annotates a pattern against an expected chirality and type.
///
/// Existing annotations must agree with the expected position.
/// Binders introduce typed bindings, wildcards introduce none.
/// Constructor arguments are checked recursively against their declared signature.
///
/// Returns the annotated pattern and its binding context in traversal order.
/// Required monomorphic type instances are created in the symbol table.
pub fn check_pattern(
    pattern: Pattern,
    expected_chi: Chirality,
    expected_ty: &Ty,
    symbol_table: &mut SymbolTable,
) -> Result<(Pattern, TypingContext), Error> {
    match pattern {
        Pattern::XVar(mut xvar) => {
            expected_ty.check(&Some(xvar.span), symbol_table)?;
            if let Some(xvar_ty) = &xvar.ty {
                check_equality(&xvar.span, symbol_table, expected_ty, xvar_ty)?;
            }
            if let Some(xvar_chi) = &xvar.chi {
                if xvar_chi != &expected_chi {
                    return Err(Error::TypingContextMismatch {
                        span: xvar.span,
                        expected: format!("{expected_chi:?}"),
                        provided: format!("{xvar_chi:?}"),
                    });
                }
            }

            xvar.ty = Some(expected_ty.clone());
            xvar.chi = Some(expected_chi.clone());

            // A pattern binder introduces a new binding with the expected type and chirality.
            let context = TypingContext {
                span: Some(xvar.span),
                bindings: vec![ContextBinding {
                    var: xvar.var.clone(),
                    chi: expected_chi.clone(),
                    ty: expected_ty.clone(),
                }],
            };

            Ok((Pattern::XVar(xvar), context))
        }
        Pattern::Wildcard { span, ty } => {
            expected_ty.check(&Some(span), symbol_table)?;
            if let Some(wild_ty) = &ty {
                check_equality(&span, symbol_table, expected_ty, wild_ty)?;
            }

            let wildcard = Pattern::Wildcard {
                span,
                ty: Some(expected_ty.clone()),
            };

            Ok((wildcard, TypingContext::default()))
        }
        Pattern::Constructor {
            span,
            name,
            args,
            ty,
        } => {
            if expected_chi != Chirality::Prd {
                return Err(Error::TypingContextMismatch {
                    span,
                    expected: format!("{expected_chi:?}"),
                    provided: "Prd".to_string(),
                });
            }

            expected_ty.check(&Some(span), symbol_table)?;

            if let Some(constructor_ty) = &ty {
                check_equality(&span, symbol_table, expected_ty, constructor_ty)?;
            }

            let type_args = match expected_ty {
                Ty::Decl { type_args, .. } => type_args,
                Ty::I64 { .. } => return Err(Error::ExpectedI64ForConstructor { span, name }),
            };

            // Instantiated constructor signatures are indexed by name and type arguments.
            let constructor_key = name.clone() + &type_args.print_to_string(None);
            match symbol_table.ctors.get(&constructor_key) {
                Some(types) => {
                    // Own the signature context so recursive checks can mutate the symbol table.
                    let constructor_context = types.clone();
                    // An existing signature must also belong to the expected data type.
                    let (ty, _) = symbol_table.lookup_ty_for_ctor(&span, &constructor_key)?;
                    check_equality(&span, symbol_table, expected_ty, &ty)?;

                    // Argument expectations come from the declaration, not from the subpatterns.
                    let (annotated_args, delta) =
                        check_patterns(args, &constructor_context, span, symbol_table)?;

                    let constructor = Pattern::Constructor {
                        span,
                        name,
                        args: annotated_args,
                        ty: Some(expected_ty.clone()),
                    };

                    Ok((constructor, delta))
                }
                None => Err(Error::Undefined {
                    span: Some(span),
                    name,
                }),
            }
        }
    }
}

/// Checks a pattern vector against the corresponding signature positions.
///
/// Each position supplies the expected chirality and type.
/// Signature binder names are independent of the names introduced by patterns.
///
/// Returns the annotated patterns and their combined binding context in order.
/// Rejects arity mismatches and duplicate binder names across the entire vector.
pub fn check_patterns(
    pattern_vec: PatternVec,
    expected_context: &TypingContext,
    span: SourceSpan,
    symbol_table: &mut SymbolTable,
) -> Result<(PatternVec, TypingContext), Error> {
    // Check arity before zipping - zip would otherwise ignore unmatched entries.
    if pattern_vec.len() != expected_context.bindings.len() {
        return Err(Error::WrongNumberOfBinders {
            span: Some(span),
            expected: expected_context.bindings.len(),
            provided: pattern_vec.len(),
        });
    }

    let mut annotated_patterns = vec![];
    let mut bindings: Vec<ContextBinding> = vec![];

    for (pattern, expected) in pattern_vec
        .into_iter()
        .zip(expected_context.bindings.iter())
    {
        let (annotated_pattern, delta) =
            check_pattern(pattern, expected.chi.clone(), &expected.ty, symbol_table)?;
        annotated_patterns.push(annotated_pattern);

        // Reject repeated names across argument patterns, including nested binders.
        for binder in delta.bindings {
            if bindings.iter().any(|collected| collected.var == binder.var) {
                return Err(Error::DefinedMultipleTimes {
                    span: Some(span),
                    name: binder.var,
                });
            } else {
                bindings.push(binder);
            }
        }
    }

    Ok((
        annotated_patterns,
        TypingContext {
            span: Some(span),
            bindings,
        },
    ))
}

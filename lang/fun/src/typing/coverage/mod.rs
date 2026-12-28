use crate::typing::Error;

use crate::{
    syntax::{
        Chirality, Clause, Name, Polarity, Ty, TypingContext, copatterns::Copattern,
        patterns::Pattern,
    },
    typing::SymbolTable,
};

/// Symbolic patterns shared by exhaustiveness and redundancy checking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoveragePattern {
    /// Accepts any subject at this position - represents both binders and wildcards.
    Wildcard,
    /// A constructor and its ordered symbolic argument patterns.
    Constructor {
        name: Name,
        args: Vec<CoveragePattern>,
    },
}

/// Classifies the explicit constructor heads of the first pattern column
/// relative to the expected datatype.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnSignature {
    /// No explicit constructors in first pattern column.
    NoConstructors,
    /// All constructors of the expected datatype are represented as heads in the first pattern column.
    Complete { constructor_names: Vec<Name> },
    /// At least one constructor is missing as an explicit head in the first pattern column.
    Incomplete { missing_name: Name },
}

/// Abstracts a Fun pattern for coverage analysis, replacing binders with wildcards and
/// preserving constructor structure and argument order.
pub fn abstract_pattern(fun_pattern: &Pattern) -> CoveragePattern {
    match fun_pattern {
        Pattern::XVar(_) => CoveragePattern::Wildcard,
        Pattern::Wildcard { .. } => CoveragePattern::Wildcard,
        Pattern::Constructor { name, args, .. } => {
            let mut abstract_vec = vec![];
            for pattern in args {
                let abstract_pattern = abstract_pattern(pattern);
                abstract_vec.push(abstract_pattern);
            }

            CoveragePattern::Constructor {
                name: name.clone(),
                args: abstract_vec,
            }
        }
    }
}

/// A destructor observation with its ordered symbolic argument patterns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageObservation {
    pub name: Name,
    pub args: Vec<CoveragePattern>,
}

/// An observation path in call order - an empty path requires no further observations.
type CoveragePath = Vec<CoverageObservation>;

/// Abstracts a Fun copattern into observations in call order, mapping an outer wildcard to an empty path.
pub fn abstract_copattern(fun_copattern: &Copattern) -> CoveragePath {
    match fun_copattern {
        Copattern::Wildcard { .. } => vec![],
        Copattern::Destructor { name, args, .. } => {
            let mut abstract_vec = vec![];
            for pattern in args {
                let abstract_pattern = abstract_pattern(pattern);
                abstract_vec.push(abstract_pattern);
            }

            vec![CoverageObservation {
                name: name.clone(),
                args: abstract_vec,
            }]
        }
        Copattern::ObservationPath {
            name, args, path, ..
        } => {
            let mut abstract_vec = vec![];
            for pattern in args {
                let abstract_pattern = abstract_pattern(pattern);
                abstract_vec.push(abstract_pattern);
            }

            let abstract_destructor = CoverageObservation {
                name: name.clone(),
                args: abstract_vec,
            };

            let mut res = vec![abstract_destructor];
            res.extend(abstract_copattern(path.as_ref()));

            res
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// A coverage matrix row containing the remaining pattern columns and observation path.
pub struct CoverageRow {
    pub patterns: Vec<CoveragePattern>,
    pub tail: CoveragePath,
}

/// Coverage rows in source order, preserving clause priority for redundancy checking.
type CoverageMatrix = Vec<CoverageRow>;

/// Builds the initial one-column coverage matrix for case clauses, preserving source order.
pub fn initial_case_matrix(clauses: &[Clause<Pattern>]) -> CoverageMatrix {
    let mut matrix = vec![];
    for clause in clauses {
        let abstract_pattern = abstract_pattern(&clause.head);

        let row = CoverageRow {
            patterns: vec![abstract_pattern],
            tail: vec![],
        };

        matrix.push(row);
    }

    matrix
}

/// Builds the initial coverage matrix for new clauses, storing clause heads as observation paths in source order.
pub fn initial_new_matrix(coclauses: &[Clause<Copattern>]) -> CoverageMatrix {
    let mut matrix = vec![];
    for coclause in coclauses {
        let abstract_copattern = abstract_copattern(&coclause.head);

        let row = CoverageRow {
            patterns: vec![],
            tail: abstract_copattern,
        };

        matrix.push(row);
    }

    matrix
}

/// The expected chirality and type of one coverage pattern column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageSubjectType {
    pub chi: Chirality,
    pub ty: Ty,
}

/// Expected subject types aligned with the pattern columns of every matrix row.
type CoverageTyping = Vec<CoverageSubjectType>;

/// Extracts expected chiralities and types from a signature context in field order.
pub fn subject_typing(context: &TypingContext) -> CoverageTyping {
    let mut coverage_typing = vec![];
    for binding in &context.bindings {
        let subject_type = CoverageSubjectType {
            chi: binding.chi.clone(),
            ty: binding.ty.clone(),
        };

        coverage_typing.push(subject_type);
    }

    coverage_typing
}

/// Describes whether further observations must be checked after the pattern columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverageReturn {
    Done,
    Codata(Ty),
}

/// Classifies a destructor return type as requiring further codata observations or completing
/// the observation path.
pub fn next_return(return_ty: &Ty, symbol_table: &SymbolTable) -> Result<CoverageReturn, Error> {
    match return_ty {
        Ty::I64 { .. } => Ok(CoverageReturn::Done),
        Ty::Decl { span, name, .. } => {
            if let Some((polarity, _, _)) = symbol_table.type_templates.get(name) {
                match polarity {
                    Polarity::Data => Ok(CoverageReturn::Done),
                    Polarity::Codata => Ok(CoverageReturn::Codata(return_ty.clone())),
                }
            } else {
                Err(Error::Undefined {
                    span: *span,
                    name: name.clone(),
                })
            }
        }
    }
}

/// Specializes a row for a constructor, expanding wildcard heads to its declared arity.
/// Requires a non-empty pattern vector.
pub fn specialize_constructor_row(
    coverage_row: &CoverageRow,
    constructor_name: &Name,
    arg_count: usize,
) -> Option<CoverageRow> {
    if let Some((first, rest)) = coverage_row.patterns.split_first() {
        match first {
            CoveragePattern::Wildcard => {
                let mut wild_vec_rest = vec![];
                for _ in 0..arg_count {
                    wild_vec_rest.push(CoveragePattern::Wildcard);
                }
                wild_vec_rest.extend_from_slice(rest);
                Some(CoverageRow {
                    patterns: wild_vec_rest,
                    tail: coverage_row.tail.clone(),
                })
            }
            CoveragePattern::Constructor { name, args } => {
                if name != constructor_name {
                    None
                } else {
                    let mut constructor_args_rest = args.clone();
                    constructor_args_rest.extend_from_slice(rest);
                    Some(CoverageRow {
                        patterns: constructor_args_rest,
                        tail: coverage_row.tail.clone(),
                    })
                }
            }
        }
    } else {
        panic!("Constructor specialization requires a non-empty pattern vector");
    }
}

/// Specialize a coverage matrix for a constructor, preserving the relative order of surviving rows.
/// Requires a non-empty pattern vector in every input row.
pub fn specialize_constructor(
    coverage_matrix: &[CoverageRow],
    constructor_name: &Name,
    arg_count: usize,
) -> CoverageMatrix {
    let mut matrix = vec![];

    for row in coverage_matrix {
        if let Some(row) = specialize_constructor_row(row, constructor_name, arg_count) {
            matrix.push(row);
        }
    }

    matrix
}

/// Builds the default matrix by keeping wildcard-headed rows and removing their first pattern column.
/// Preserves observation paths and row order.
/// Requires a non-empty pattern vector in every input row.
pub fn default_matrix(coverage_matrix: &[CoverageRow]) -> CoverageMatrix {
    let mut matrix = vec![];

    for row in coverage_matrix {
        if let Some((first, rest)) = row.patterns.split_first() {
            match first {
                CoveragePattern::Wildcard => {
                    let new_row = CoverageRow {
                        patterns: rest.to_vec(),
                        tail: row.tail.clone(),
                    };
                    matrix.push(new_row);
                }
                CoveragePattern::Constructor { .. } => {}
            }
        } else {
            panic!("Default matrix requires a non-empty pattern vector")
        }
    }

    matrix
}

/// Specializes a row for a destructor by turning its first observation's arguments into pattern columns.
/// Requires an empty pattern vector and a non-empty observation path.
pub fn specialize_destructor_row(
    coverage_row: &CoverageRow,
    destructor_name: &Name,
) -> Option<CoverageRow> {
    if !coverage_row.patterns.is_empty() || coverage_row.tail.is_empty() {
        panic!("No patterns allowed and observation path must contain at least one element")
    }

    if let Some((first, rest)) = coverage_row.tail.split_first() {
        if &first.name != destructor_name {
            None
        } else {
            Some(CoverageRow {
                patterns: first.args.clone(),
                tail: rest.to_vec(),
            })
        }
    } else {
        panic!("Observation path must contain at least one observation")
    }
}

/// Specializes a coverage matrix for a destructor, preserving the relative order of surviving rows.
/// Requires empty pattern vectors and non-empty observation paths in all input rows.
pub fn specialize_destructor(
    coverage_matrix: &[CoverageRow],
    destructor_name: &Name,
) -> CoverageMatrix {
    let mut matrix = vec![];

    for row in coverage_matrix {
        if let Some(row) = specialize_destructor_row(row, destructor_name) {
            matrix.push(row);
        }
    }

    matrix
}

/// Collects distinct constructor names from the first pattern column in order of first occurence.
/// Requires a non-empty pattern vector in every input row.
pub fn head_constructors(coverage_matrix: &[CoverageRow]) -> Vec<Name> {
    let mut names = vec![];

    for row in coverage_matrix {
        if let Some((first, _)) = row.patterns.split_first() {
            match first {
                CoveragePattern::Constructor { name, .. } => {
                    if !names.contains(name) {
                        names.push(name.clone());
                    }
                }
                CoveragePattern::Wildcard => {}
            }
        } else {
            panic!("Each row must contain at least one pattern")
        }
    }

    names
}

/// Classifies the constructor heads of a well-typed pattern column against its expected datatype.
/// Returns the complete constructor familiy or one missing constructor.
pub fn column_signature(
    expected_type: &CoverageSubjectType,
    constructor_names: &[Name],
    symbol_table: &SymbolTable,
) -> Result<ColumnSignature, Error> {
    if constructor_names.is_empty() {
        Ok(ColumnSignature::NoConstructors)
    } else {
        if expected_type.chi != Chirality::Prd {
            panic!("Constructor heads require a producer column")
        }

        match &expected_type.ty {
            Ty::I64 { .. } => panic!("Constructor heads require a declared data type"),
            Ty::Decl { span, name, .. } => match symbol_table.type_templates.get(name) {
                None => Err(Error::Undefined {
                    span: *span,
                    name: name.clone(),
                }),
                Some((polarity, _, xtor_names)) => match polarity {
                    Polarity::Codata => panic!("Constructor heads require a data type"),
                    Polarity::Data => {
                        for name in xtor_names {
                            if !constructor_names.contains(name) {
                                return Ok(ColumnSignature::Incomplete {
                                    missing_name: name.clone(),
                                });
                            }
                        }
                        Ok(ColumnSignature::Complete {
                            constructor_names: xtor_names.clone(),
                        })
                    }
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_module;
    use crate::syntax::{Lit, Term, TypeArgs, XVar, context::ContextBinding, util::dummy_span};
    use crate::typing::build_symbol_table;

    fn nat() -> Ty {
        Ty::mk_decl("Nat", TypeArgs::default())
    }

    fn binder(name: &str, chi: Chirality) -> Pattern {
        Pattern::XVar(XVar {
            span: dummy_span(),
            var: name.to_owned(),
            ty: Some(nat()),
            chi: Some(chi),
        })
    }

    fn wildcard() -> Pattern {
        Pattern::Wildcard {
            span: dummy_span(),
            ty: Some(nat()),
        }
    }

    fn constructor(name: &str, args: Vec<Pattern>) -> Pattern {
        Pattern::Constructor {
            span: dummy_span(),
            name: name.to_owned(),
            args,
            ty: None,
        }
    }

    fn destructor(name: &str, args: Vec<Pattern>) -> Copattern {
        Copattern::Destructor {
            span: dummy_span(),
            name: name.to_owned(),
            args,
            ty: None,
        }
    }

    fn followed_by(name: &str, args: Vec<Pattern>, path: Copattern) -> Copattern {
        Copattern::ObservationPath {
            span: dummy_span(),
            name: name.to_owned(),
            args,
            path: Box::new(path),
            ty: None,
        }
    }

    fn outer_wildcard() -> Copattern {
        Copattern::Wildcard {
            span: dummy_span(),
            ty: None,
        }
    }

    fn con(name: &str, args: Vec<CoveragePattern>) -> CoveragePattern {
        CoveragePattern::Constructor {
            name: name.to_owned(),
            args,
        }
    }

    fn obs(name: &str, args: Vec<CoveragePattern>) -> CoverageObservation {
        CoverageObservation {
            name: name.to_owned(),
            args,
        }
    }

    // Matrix construction only inspects clause heads; the body is a placeholder.
    fn clause<H>(head: H) -> Clause<H> {
        Clause {
            span: dummy_span(),
            head,
            context: TypingContext::default(),
            body: Term::Lit(Lit::mk(0)),
        }
    }

    fn signature() -> SymbolTable {
        let program = parse_module(
            r#"
            data Nat { Zero, Succ(pred: Nat) }
            codata Stream { head: Nat, tail: Stream }
            codata Source[A] { read: A }
        "#,
        )
        .expect("The declaration fixture must parse");

        build_symbol_table(&program).expect("The declaration fixture must have valid signatures")
    }

    #[test]
    fn binders_of_both_chiralities_abstract_to_wildcards() {
        for chi in [Chirality::Prd, Chirality::Cns] {
            assert_eq!(
                abstract_pattern(&binder("x", chi)),
                CoveragePattern::Wildcard
            );
        }
    }

    #[test]
    fn pattern_wildcard_abstracts_to_wildcard() {
        assert_eq!(abstract_pattern(&wildcard()), CoveragePattern::Wildcard);
    }

    #[test]
    fn nullary_constructor_remains_a_constructor() {
        assert_eq!(
            abstract_pattern(&constructor("Zero", vec![])),
            con("Zero", vec![])
        );
    }

    #[test]
    fn nested_constructor_structure_is_preserved_without_changing_the_source() {
        let pattern = constructor(
            "Succ",
            vec![constructor("Succ", vec![binder("x", Chirality::Prd)])],
        );
        let original = pattern.clone();

        assert_eq!(
            abstract_pattern(&pattern),
            con("Succ", vec![con("Succ", vec![CoveragePattern::Wildcard])])
        );
        assert_eq!(pattern, original);
    }

    #[test]
    fn constructor_argument_order_is_preserved() {
        let pattern = constructor(
            "Pair",
            vec![
                constructor("Zero", vec![]),
                constructor("Succ", vec![wildcard()]),
            ],
        );

        assert_eq!(
            abstract_pattern(&pattern),
            con(
                "Pair",
                vec![
                    con("Zero", vec![]),
                    con("Succ", vec![CoveragePattern::Wildcard]),
                ]
            )
        );
    }

    #[test]
    fn outer_copattern_wildcard_abstracts_to_an_empty_path() {
        assert!(abstract_copattern(&outer_wildcard()).is_empty());
    }

    #[test]
    fn nullary_destructor_is_one_observation_not_an_empty_path() {
        assert_eq!(
            abstract_copattern(&destructor("head", vec![])),
            vec![obs("head", vec![])]
        );
    }

    #[test]
    fn destructor_arguments_reuse_nested_pattern_abstraction() {
        let path = destructor(
            "apply",
            vec![constructor("Succ", vec![binder("x", Chirality::Prd)])],
        );

        assert_eq!(
            abstract_copattern(&path),
            vec![obs(
                "apply",
                vec![con("Succ", vec![CoveragePattern::Wildcard])]
            )]
        );
    }

    #[test]
    fn observation_order_and_arguments_are_preserved_without_changing_the_source() {
        let path = followed_by(
            "apply",
            vec![constructor("Zero", vec![])],
            followed_by("tail", vec![], destructor("head", vec![])),
        );
        let original = path.clone();

        assert_eq!(
            abstract_copattern(&path),
            vec![
                obs("apply", vec![con("Zero", vec![])]),
                obs("tail", vec![]),
                obs("head", vec![]),
            ]
        );
        assert_eq!(path, original);
    }

    #[test]
    fn empty_clause_lists_produce_empty_matrices() {
        assert!(initial_case_matrix(&[]).is_empty());
        assert!(initial_new_matrix(&[]).is_empty());
    }

    #[test]
    fn case_matrix_preserves_order_and_keeps_nested_arguments_in_one_column() {
        let clauses = vec![
            clause(constructor("Succ", vec![constructor("Zero", vec![])])),
            clause(binder("x", Chirality::Prd)),
            clause(constructor("Zero", vec![])),
        ];

        assert_eq!(
            initial_case_matrix(&clauses),
            vec![
                CoverageRow {
                    patterns: vec![con("Succ", vec![con("Zero", vec![])])],
                    tail: vec![]
                },
                CoverageRow {
                    patterns: vec![CoveragePattern::Wildcard],
                    tail: vec![]
                },
                CoverageRow {
                    patterns: vec![con("Zero", vec![])],
                    tail: vec![]
                },
            ]
        );
    }

    #[test]
    fn case_wildcard_starts_with_one_pattern_column() {
        assert_eq!(
            initial_case_matrix(&[clause(wildcard())]),
            vec![CoverageRow {
                patterns: vec![CoveragePattern::Wildcard],
                tail: vec![],
            }]
        );
    }

    #[test]
    fn new_matrix_preserves_long_short_and_wildcard_clause_order() {
        let clauses = vec![
            clause(followed_by(
                "apply",
                vec![constructor("Zero", vec![])],
                destructor("head", vec![]),
            )),
            clause(destructor("apply", vec![binder("x", Chirality::Prd)])),
            clause(outer_wildcard()),
        ];

        assert_eq!(
            initial_new_matrix(&clauses),
            vec![
                CoverageRow {
                    patterns: vec![],
                    tail: vec![obs("apply", vec![con("Zero", vec![])]), obs("head", vec![])]
                },
                CoverageRow {
                    patterns: vec![],
                    tail: vec![obs("apply", vec![CoveragePattern::Wildcard])]
                },
                CoverageRow {
                    patterns: vec![],
                    tail: vec![]
                },
            ]
        );
    }

    #[test]
    fn outer_wildcard_is_a_present_row_and_does_not_remove_later_rows() {
        let clauses = vec![clause(outer_wildcard()), clause(destructor("head", vec![]))];
        let matrix = initial_new_matrix(&clauses);

        assert_eq!(
            matrix,
            vec![
                CoverageRow {
                    patterns: vec![],
                    tail: vec![]
                },
                CoverageRow {
                    patterns: vec![],
                    tail: vec![obs("head", vec![])]
                },
            ]
        );

        assert_ne!(
            initial_new_matrix(&[]),
            initial_new_matrix(&[clause(outer_wildcard())])
        );
    }

    #[test]
    fn empty_context_has_empty_subject_typing() {
        assert!(subject_typing(&TypingContext::default()).is_empty());
    }

    #[test]
    fn subject_typing_preserves_order_chiralities_and_types() {
        let stream = Ty::mk_decl("Stream", TypeArgs::default());
        let context = TypingContext {
            span: Some(dummy_span()),
            bindings: vec![
                ContextBinding {
                    var: "x".to_owned(),
                    chi: Chirality::Prd,
                    ty: nat(),
                },
                ContextBinding {
                    var: "alpha".to_owned(),
                    chi: Chirality::Cns,
                    ty: stream.clone(),
                },
                ContextBinding {
                    var: "n".to_owned(),
                    chi: Chirality::Prd,
                    ty: Ty::mk_i64(),
                },
            ],
        };
        let original = context.clone();

        assert_eq!(
            subject_typing(&context),
            vec![
                CoverageSubjectType {
                    chi: Chirality::Prd,
                    ty: nat()
                },
                CoverageSubjectType {
                    chi: Chirality::Cns,
                    ty: stream
                },
                CoverageSubjectType {
                    chi: Chirality::Prd,
                    ty: Ty::mk_i64()
                },
            ]
        );
        assert_eq!(context, original);

        let mut renamed = context.clone();
        for (index, binding) in renamed.bindings.iter_mut().enumerate() {
            binding.var = format!("renamed_{index}");
        }

        assert_eq!(subject_typing(&context), subject_typing(&renamed));
    }

    #[test]
    fn integer_return_requires_no_observations() {
        assert_eq!(
            next_return(&Ty::mk_i64(), &SymbolTable::default()).expect("i64 must be classified"),
            CoverageReturn::Done
        );
    }

    #[test]
    fn data_return_requires_no_observations() {
        assert_eq!(
            next_return(&nat(), &signature()).expect("Nat must be classified"),
            CoverageReturn::Done
        );
    }

    #[test]
    fn codata_return_keeps_its_full_type() {
        let stream = Ty::mk_decl("Stream", TypeArgs::default());

        assert_eq!(
            next_return(&stream, &signature()).expect("Stream must be classified"),
            CoverageReturn::Codata(stream)
        );
    }

    #[test]
    fn generic_codata_returns_preserve_type_arguments_without_creating_instances() {
        let table = signature();
        let original = table.clone();

        assert!(table.types.is_empty());

        for element_ty in [nat(), Ty::mk_i64()] {
            let source = Ty::mk_decl("Source", TypeArgs::mk(vec![element_ty]));

            assert_eq!(
                next_return(&source, &table).expect("Source must be classified"),
                CoverageReturn::Codata(source)
            );
        }

        assert_eq!(table, original);
    }

    #[test]
    fn unknown_return_type_preserves_name_and_source_span_in_the_error() {
        let span = miette::SourceSpan::from(7..12);
        let ty = Ty::Decl {
            span: Some(span),
            name: "Missing".to_owned(),
            type_args: TypeArgs::default(),
        };

        let error = next_return(&ty, &signature()).expect_err("An unknown type must be rejected");

        match error {
            Error::Undefined {
                span: found_span,
                name,
            } => {
                assert_eq!(found_span, Some(span));
                assert_eq!(name, "Missing");
            }
            other => panic!("Expected Undefined, got {other:?}"),
        }
    }

    #[test]
    fn unknown_return_type_can_have_no_source_span() {
        let error = next_return(&Ty::mk_decl("Missing", TypeArgs::default()), &signature())
            .expect_err("An unknown type must be rejected");

        assert!(matches!(error, Error::Undefined { span: None, name } if name == "Missing"));
    }

    #[test]
    fn matching_constructor_expands_arguments_before_remaining_columns() {
        let name = "Pair".to_owned();
        let row = CoverageRow {
            patterns: vec![
                con(
                    "Pair",
                    vec![
                        con("Succ", vec![CoveragePattern::Wildcard]),
                        con("Zero", vec![]),
                    ],
                ),
                con("Zero", vec![]),
                CoveragePattern::Wildcard,
            ],
            tail: vec![obs("tail", vec![]), obs("head", vec![])],
        };
        let original = row.clone();

        let result = specialize_constructor_row(&row, &name, 2);

        assert_eq!(
            result,
            Some(CoverageRow {
                patterns: vec![
                    con("Succ", vec![CoveragePattern::Wildcard]),
                    con("Zero", vec![]),
                    con("Zero", vec![]),
                    CoveragePattern::Wildcard,
                ],
                tail: original.tail.clone(),
            })
        );
        assert_eq!(row, original);
    }

    #[test]
    fn different_constructor_discards_the_row() {
        let row = CoverageRow {
            patterns: vec![con("Zero", vec![]), CoveragePattern::Wildcard],
            tail: vec![obs("head", vec![])],
        };
        let original = row.clone();

        assert_eq!(
            specialize_constructor_row(&row, &"Succ".to_owned(), 1),
            None
        );
        assert_eq!(row, original);
    }

    #[test]
    fn wildcard_expands_to_declared_arity_and_preserves_rest_and_tail() {
        let row = CoverageRow {
            patterns: vec![CoveragePattern::Wildcard, con("Zero", vec![])],
            tail: vec![
                obs("apply", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                obs("head", vec![]),
            ],
        };
        let original = row.clone();

        assert_eq!(
            specialize_constructor_row(&row, &"Triple".to_owned(), 3),
            Some(CoverageRow {
                patterns: vec![
                    CoveragePattern::Wildcard,
                    CoveragePattern::Wildcard,
                    CoveragePattern::Wildcard,
                    con("Zero", vec![]),
                ],
                tail: original.tail.clone(),
            })
        );
        assert_eq!(row, original);
    }

    #[test]
    fn nullary_constructor_removes_the_head_without_discarding_the_row() {
        let row = CoverageRow {
            patterns: vec![con("Zero", vec![])],
            tail: vec![],
        };

        assert_eq!(
            specialize_constructor_row(&row, &"Zero".to_owned(), 0),
            Some(CoverageRow {
                patterns: vec![],
                tail: vec![],
            })
        );
    }

    #[test]
    fn wildcard_for_a_nullary_constructor_adds_no_columns() {
        let row = CoverageRow {
            patterns: vec![
                CoveragePattern::Wildcard,
                con("Succ", vec![con("Zero", vec![])]),
            ],
            tail: vec![obs("head", vec![])],
        };

        assert_eq!(
            specialize_constructor_row(&row, &"Zero".to_owned(), 0),
            Some(CoverageRow {
                patterns: vec![con("Succ", vec![con("Zero", vec![])])],
                tail: vec![obs("head", vec![])],
            })
        );
    }

    #[test]
    #[should_panic(expected = "Constructor specialization requires a non-empty pattern vector")]
    fn constructor_row_specialization_rejects_an_empty_pattern_vector() {
        let row = CoverageRow {
            patterns: vec![],
            tail: vec![obs("head", vec![])],
        };

        let _ = specialize_constructor_row(&row, &"Zero".to_owned(), 0);
    }

    #[test]
    fn constructor_specialization_accepts_an_empty_matrix() {
        assert!(specialize_constructor(&[], &"Succ".to_owned(), 1).is_empty());
    }

    #[test]
    fn constructor_specialization_returns_an_empty_matrix_when_no_row_survives() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![con("Zero", vec![])],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![con("Zero", vec![])],
                tail: vec![obs("head", vec![])],
            },
        ];
        let original = matrix.clone();

        assert!(specialize_constructor(&matrix, &"Succ".to_owned(), 1).is_empty());
        assert_eq!(matrix, original);
    }

    #[test]
    fn constructor_specialization_preserves_surviving_row_order_and_paths() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![
                    con("Succ", vec![con("Zero", vec![])]),
                    CoveragePattern::Wildcard,
                ],
                tail: vec![obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![con("Zero", vec![]), CoveragePattern::Wildcard],
                tail: vec![obs("tail", vec![])],
            },
            CoverageRow {
                patterns: vec![CoveragePattern::Wildcard, CoveragePattern::Wildcard],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![
                    con("Succ", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                    CoveragePattern::Wildcard,
                ],
                tail: vec![obs("tail", vec![]), obs("head", vec![])],
            },
        ];
        let original = matrix.clone();

        assert_eq!(
            specialize_constructor(&matrix, &"Succ".to_owned(), 1),
            vec![
                CoverageRow {
                    patterns: vec![con("Zero", vec![]), CoveragePattern::Wildcard],
                    tail: vec![obs("head", vec![])],
                },
                CoverageRow {
                    patterns: vec![CoveragePattern::Wildcard, CoveragePattern::Wildcard],
                    tail: vec![],
                },
                CoverageRow {
                    patterns: vec![
                        con("Succ", vec![CoveragePattern::Wildcard]),
                        CoveragePattern::Wildcard
                    ],
                    tail: vec![obs("tail", vec![]), obs("head", vec![])],
                },
            ]
        );
        assert_eq!(matrix, original);
    }

    #[test]
    fn nullary_matrix_specialization_preserves_empty_surviving_rows() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![con("Succ", vec![CoveragePattern::Wildcard])],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![CoveragePattern::Wildcard],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![con("Zero", vec![])],
                tail: vec![obs("head", vec![])],
            },
        ];

        assert_eq!(
            specialize_constructor(&matrix, &"Zero".to_owned(), 0),
            vec![
                CoverageRow {
                    patterns: vec![],
                    tail: vec![]
                },
                CoverageRow {
                    patterns: vec![],
                    tail: vec![obs("head", vec![])]
                },
            ]
        );
    }

    #[test]
    fn default_matrix_accepts_an_empty_matrix() {
        assert!(default_matrix(&[]).is_empty());
    }

    #[test]
    fn default_matrix_discards_constructor_heads_even_with_nested_wildcards() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![con("Zero", vec![]), CoveragePattern::Wildcard],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![
                    con("Succ", vec![CoveragePattern::Wildcard]),
                    CoveragePattern::Wildcard,
                ],
                tail: vec![obs("head", vec![])],
            },
        ];
        let original = matrix.clone();

        assert!(default_matrix(&matrix).is_empty());
        assert_eq!(matrix, original);
    }

    #[test]
    fn default_matrix_removes_only_the_first_column_and_preserves_rest_and_path() {
        let matrix = vec![CoverageRow {
            patterns: vec![
                CoveragePattern::Wildcard,
                con("Succ", vec![con("Zero", vec![])]),
                CoveragePattern::Wildcard,
                con("Zero", vec![]),
            ],
            tail: vec![
                obs("apply", vec![CoveragePattern::Wildcard]),
                obs("head", vec![]),
            ],
        }];
        let original = matrix.clone();

        assert_eq!(
            default_matrix(&matrix),
            vec![CoverageRow {
                patterns: vec![
                    con("Succ", vec![con("Zero", vec![])]),
                    CoveragePattern::Wildcard,
                    con("Zero", vec![])
                ],
                tail: original[0].tail.clone(),
            }]
        );
        assert_eq!(matrix, original);
    }

    #[test]
    fn default_matrix_preserves_surviving_order_paths_and_duplicate_rows() {
        let first = CoverageRow {
            patterns: vec![CoveragePattern::Wildcard, con("Zero", vec![])],
            tail: vec![obs("head", vec![])],
        };
        let matrix = vec![
            first.clone(),
            CoverageRow {
                patterns: vec![con("Zero", vec![]), CoveragePattern::Wildcard],
                tail: vec![obs("tail", vec![])],
            },
            CoverageRow {
                patterns: vec![
                    CoveragePattern::Wildcard,
                    con("Succ", vec![CoveragePattern::Wildcard]),
                ],
                tail: vec![],
            },
            first,
        ];
        let original = matrix.clone();

        assert_eq!(
            default_matrix(&matrix),
            vec![
                CoverageRow {
                    patterns: vec![con("Zero", vec![])],
                    tail: vec![obs("head", vec![])]
                },
                CoverageRow {
                    patterns: vec![con("Succ", vec![CoveragePattern::Wildcard])],
                    tail: vec![]
                },
                CoverageRow {
                    patterns: vec![con("Zero", vec![])],
                    tail: vec![obs("head", vec![])]
                },
            ]
        );
        assert_eq!(matrix, original);
    }

    #[test]
    fn default_matrix_keeps_a_completed_row_after_removing_the_last_wildcard() {
        let result = default_matrix(&[CoverageRow {
            patterns: vec![CoveragePattern::Wildcard],
            tail: vec![],
        }]);

        assert_eq!(
            result,
            vec![CoverageRow {
                patterns: vec![],
                tail: vec![]
            }]
        );
    }

    #[test]
    fn default_matrix_preserves_observations_after_removing_the_last_pattern() {
        assert_eq!(
            default_matrix(&[CoverageRow {
                patterns: vec![CoveragePattern::Wildcard],
                tail: vec![obs("tail", vec![]), obs("head", vec![])],
            }]),
            vec![CoverageRow {
                patterns: vec![],
                tail: vec![obs("tail", vec![]), obs("head", vec![])],
            }]
        );
    }

    #[test]
    #[should_panic(expected = "Default matrix requires a non-empty pattern vector")]
    fn default_matrix_rejects_a_row_without_pattern_columns() {
        let matrix = vec![CoverageRow {
            patterns: vec![],
            tail: vec![obs("head", vec![])],
        }];

        let _ = default_matrix(&matrix);
    }

    #[test]
    #[should_panic(expected = "Default matrix requires a non-empty pattern vector")]
    fn default_matrix_checks_the_precondition_for_every_row() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![CoveragePattern::Wildcard],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![],
            },
        ];

        let _ = default_matrix(&matrix);
    }

    #[test]
    fn matching_destructor_turns_arguments_into_columns_and_preserves_the_remaining_path() {
        let row = CoverageRow {
            patterns: vec![],
            tail: vec![
                obs(
                    "combine",
                    vec![
                        con("Zero", vec![]),
                        con("Succ", vec![CoveragePattern::Wildcard]),
                        CoveragePattern::Wildcard,
                    ],
                ),
                obs("tail", vec![]),
                obs("head", vec![]),
            ],
        };
        let original = row.clone();

        assert_eq!(
            specialize_destructor_row(&row, &"combine".to_owned()),
            Some(CoverageRow {
                patterns: vec![
                    con("Zero", vec![]),
                    con("Succ", vec![CoveragePattern::Wildcard]),
                    CoveragePattern::Wildcard
                ],
                tail: vec![obs("tail", vec![]), obs("head", vec![])],
            })
        );
        assert_eq!(row, original);
    }

    #[test]
    fn different_first_destructor_discards_the_row_even_if_a_later_observation_matches() {
        let row = CoverageRow {
            patterns: vec![],
            tail: vec![obs("tail", vec![]), obs("head", vec![])],
        };
        let original = row.clone();

        assert_eq!(specialize_destructor_row(&row, &"head".to_owned()), None);
        assert_eq!(row, original);
    }

    #[test]
    fn nullary_destructor_preserves_the_remaining_observations_without_adding_columns() {
        let row = CoverageRow {
            patterns: vec![],
            tail: vec![obs("tail", vec![]), obs("head", vec![])],
        };

        assert_eq!(
            specialize_destructor_row(&row, &"tail".to_owned()),
            Some(CoverageRow {
                patterns: vec![],
                tail: vec![obs("head", vec![])],
            })
        );
    }

    #[test]
    fn final_destructor_with_arguments_produces_columns_and_an_empty_tail() {
        let row = CoverageRow {
            patterns: vec![],
            tail: vec![obs(
                "apply",
                vec![con("Succ", vec![CoveragePattern::Wildcard])],
            )],
        };

        assert_eq!(
            specialize_destructor_row(&row, &"apply".to_owned()),
            Some(CoverageRow {
                patterns: vec![con("Succ", vec![CoveragePattern::Wildcard])],
                tail: vec![],
            })
        );
    }

    #[test]
    fn final_nullary_destructor_preserves_a_completed_row() {
        let row = CoverageRow {
            patterns: vec![],
            tail: vec![obs("head", vec![])],
        };

        assert_eq!(
            specialize_destructor_row(&row, &"head".to_owned()),
            Some(CoverageRow {
                patterns: vec![],
                tail: vec![],
            })
        );
    }

    #[test]
    #[should_panic(
        expected = "No patterns allowed and observation path must contain at least one element"
    )]
    fn destructor_row_specialization_rejects_remaining_pattern_columns() {
        let row = CoverageRow {
            patterns: vec![CoveragePattern::Wildcard],
            tail: vec![obs("head", vec![])],
        };

        let _ = specialize_destructor_row(&row, &"head".to_owned());
    }

    #[test]
    #[should_panic(
        expected = "No patterns allowed and observation path must contain at least one element"
    )]
    fn destructor_row_specialization_rejects_an_empty_observation_path() {
        // Short clauses must be handled before destructor specialization is called.
        let row = CoverageRow {
            patterns: vec![],
            tail: vec![],
        };

        let _ = specialize_destructor_row(&row, &"head".to_owned());
    }

    #[test]
    fn destructor_specialization_accepts_an_empty_matrix() {
        assert!(specialize_destructor(&[], &"head".to_owned()).is_empty());
    }

    #[test]
    fn destructor_specialization_returns_an_empty_matrix_when_no_first_observation_matches() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("tail", vec![]), obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("apply", vec![CoveragePattern::Wildcard])],
            },
        ];
        let original = matrix.clone();

        assert!(specialize_destructor(&matrix, &"head".to_owned()).is_empty());
        assert_eq!(matrix, original);
    }

    #[test]
    fn destructor_specialization_preserves_surviving_order_paths_and_duplicate_rows() {
        let long = CoverageRow {
            patterns: vec![],
            tail: vec![obs("apply", vec![con("Zero", vec![])]), obs("head", vec![])],
        };
        let matrix = vec![
            long.clone(),
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("apply", vec![CoveragePattern::Wildcard])],
            },
            long,
        ];
        let original = matrix.clone();

        assert_eq!(
            specialize_destructor(&matrix, &"apply".to_owned()),
            vec![
                CoverageRow {
                    patterns: vec![con("Zero", vec![])],
                    tail: vec![obs("head", vec![])]
                },
                CoverageRow {
                    patterns: vec![CoveragePattern::Wildcard],
                    tail: vec![]
                },
                CoverageRow {
                    patterns: vec![con("Zero", vec![])],
                    tail: vec![obs("head", vec![])]
                },
            ]
        );
        assert_eq!(matrix, original);
    }

    #[test]
    #[should_panic(
        expected = "No patterns allowed and observation path must contain at least one element"
    )]
    fn destructor_specialization_checks_pattern_columns_in_every_row() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![CoveragePattern::Wildcard],
                tail: vec![obs("tail", vec![])],
            },
        ];

        let _ = specialize_destructor(&matrix, &"head".to_owned());
    }

    #[test]
    #[should_panic(
        expected = "No patterns allowed and observation path must contain at least one element"
    )]
    fn destructor_specialization_checks_observation_paths_in_every_row() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![],
            },
        ];

        let _ = specialize_destructor(&matrix, &"head".to_owned());
    }

    #[test]
    fn head_constructors_accepts_an_empty_matrix() {
        assert!(head_constructors(&[]).is_empty());
    }

    #[test]
    fn head_constructors_ignores_wildcard_heads_other_columns_and_paths() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![CoveragePattern::Wildcard, con("Zero", vec![])],
                tail: vec![obs(
                    "apply",
                    vec![con("Succ", vec![CoveragePattern::Wildcard])],
                )],
            },
            CoverageRow {
                patterns: vec![
                    CoveragePattern::Wildcard,
                    con("Succ", vec![CoveragePattern::Wildcard]),
                ],
                tail: vec![],
            },
        ];

        assert!(head_constructors(&matrix).is_empty());
    }

    #[test]
    fn head_constructors_does_not_collect_nested_constructor_names() {
        let matrix = vec![CoverageRow {
            patterns: vec![con("Succ", vec![con("Zero", vec![])])],
            tail: vec![],
        }];

        assert_eq!(head_constructors(&matrix), vec!["Succ".to_owned()]);
    }

    #[test]
    fn head_constructors_deduplicates_in_first_occurrence_order_without_changing_the_matrix() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![con("Succ", vec![CoveragePattern::Wildcard])],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![CoveragePattern::Wildcard],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![con("Zero", vec![])],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![con("Succ", vec![con("Zero", vec![])])],
                tail: vec![obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![con("Zero", vec![])],
                tail: vec![],
            },
        ];
        let original = matrix.clone();

        assert_eq!(
            head_constructors(&matrix),
            vec!["Succ".to_owned(), "Zero".to_owned()]
        );
        assert_eq!(matrix, original);
    }

    #[test]
    #[should_panic(expected = "Each row must contain at least one pattern")]
    fn head_constructors_checks_the_precondition_for_every_row() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![CoveragePattern::Wildcard],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![],
            },
        ];

        let _ = head_constructors(&matrix);
    }

    #[test]
    fn column_signature_with_no_heads_also_accepts_integer_and_consumer_positions() {
        let positions = [
            CoverageSubjectType {
                chi: Chirality::Prd,
                ty: nat(),
            },
            CoverageSubjectType {
                chi: Chirality::Prd,
                ty: Ty::mk_i64(),
            },
            CoverageSubjectType {
                chi: Chirality::Cns,
                ty: Ty::mk_decl("Stream", TypeArgs::default()),
            },
        ];
        let table = signature();

        for expected in positions {
            assert_eq!(
                column_signature(&expected, &[], &table)
                    .expect("Wildcard-only columns must be classified"),
                ColumnSignature::NoConstructors
            );
        }
    }

    #[test]
    fn complete_column_signature_uses_declaration_order_independently_of_head_order() {
        let expected = CoverageSubjectType {
            chi: Chirality::Prd,
            ty: nat(),
        };
        let table = signature();

        for names in [
            vec!["Zero".to_owned(), "Succ".to_owned()],
            vec!["Succ".to_owned(), "Zero".to_owned()],
        ] {
            assert_eq!(
                column_signature(&expected, &names, &table).expect("Nat heads must be classified"),
                ColumnSignature::Complete {
                    constructor_names: vec!["Zero".to_owned(), "Succ".to_owned()],
                }
            );
        }
    }

    #[test]
    fn incomplete_column_signature_identifies_the_missing_nat_constructor() {
        let expected = CoverageSubjectType {
            chi: Chirality::Prd,
            ty: nat(),
        };
        let table = signature();

        for (present, missing) in [("Succ", "Zero"), ("Zero", "Succ")] {
            assert_eq!(
                column_signature(&expected, &[present.to_owned()], &table)
                    .expect("Nat heads must be classified"),
                ColumnSignature::Incomplete {
                    missing_name: missing.to_owned(),
                }
            );
        }
    }

    #[test]
    fn incomplete_column_signature_selects_the_first_missing_name_in_declaration_order() {
        let program =
            parse_module("data Color { Red, Green, Blue }").expect("The fixture must parse");
        let table = build_symbol_table(&program).expect("The fixture must have valid signatures");

        let expected = CoverageSubjectType {
            chi: Chirality::Prd,
            ty: Ty::mk_decl("Color", TypeArgs::default()),
        };

        assert_eq!(
            column_signature(&expected, &["Blue".to_owned()], &table)
                .expect("Color heads must be classified"),
            ColumnSignature::Incomplete {
                missing_name: "Red".to_owned()
            }
        );
    }

    #[test]
    fn column_signature_uses_the_generic_template_without_creating_instances() {
        let program = parse_module("data List[A] { Nil, Cons(x: A, xs: List[A]) }")
            .expect("The fixture must parse");
        let table = build_symbol_table(&program).expect("The fixture must have valid signatures");
        let original = table.clone();

        let expected = CoverageSubjectType {
            chi: Chirality::Prd,
            ty: Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_i64()])),
        };

        assert!(table.types.is_empty());

        assert_eq!(
            column_signature(&expected, &["Cons".to_owned(), "Nil".to_owned()], &table)
                .expect("List heads must be classified"),
            ColumnSignature::Complete {
                constructor_names: vec!["Nil".to_owned(), "Cons".to_owned()],
            }
        );

        assert_eq!(table, original);
    }

    #[test]
    fn column_signature_reports_unknown_types_with_their_name_and_optional_span() {
        let table = signature();

        for span in [None, Some(miette::SourceSpan::from(4..11))] {
            let expected = CoverageSubjectType {
                chi: Chirality::Prd,
                ty: Ty::Decl {
                    span,
                    name: "Missing".to_owned(),
                    type_args: TypeArgs::default(),
                },
            };

            let error = column_signature(&expected, &["Zero".to_owned()], &table)
                .expect_err("An unknown type must be rejected");

            match error {
                Error::Undefined {
                    span: found_span,
                    name,
                } => {
                    assert_eq!(found_span, span);
                    assert_eq!(name, "Missing");
                }
                other => panic!("Expected Undefined, got {other:?}"),
            }
        }
    }

    #[test]
    #[should_panic(expected = "Constructor heads require a producer column")]
    fn column_signature_rejects_constructor_heads_in_a_consumer_column() {
        let expected = CoverageSubjectType {
            chi: Chirality::Cns,
            ty: nat(),
        };

        let _ = column_signature(&expected, &["Zero".to_owned()], &signature());
    }

    #[test]
    #[should_panic(expected = "Constructor heads require a declared data type")]
    fn column_signature_rejects_constructor_heads_for_integers() {
        let expected = CoverageSubjectType {
            chi: Chirality::Prd,
            ty: Ty::mk_i64(),
        };

        let _ = column_signature(&expected, &["Zero".to_owned()], &signature());
    }

    #[test]
    #[should_panic(expected = "Constructor heads require a data type")]
    fn column_signature_rejects_constructor_heads_for_codata() {
        let expected = CoverageSubjectType {
            chi: Chirality::Prd,
            ty: Ty::mk_decl("Stream", TypeArgs::default()),
        };

        let _ = column_signature(&expected, &["Zero".to_owned()], &signature());
    }

    #[test]
    fn head_collection_and_column_signature_classify_only_outer_constructor_coverage() {
        let clauses = vec![
            clause(constructor("Succ", vec![constructor("Zero", vec![])])),
            clause(constructor("Zero", vec![])),
        ];
        let matrix = initial_case_matrix(&clauses);
        let names = head_constructors(&matrix);

        let expected = CoverageSubjectType {
            chi: Chirality::Prd,
            ty: nat(),
        };

        // Succ(Succ(x)) is still missing, despite complete outer constructor heads.
        assert_eq!(
            column_signature(&expected, &names, &signature())
                .expect("Nat heads must be classified"),
            ColumnSignature::Complete {
                constructor_names: vec!["Zero".to_owned(), "Succ".to_owned()],
            }
        );
    }
}

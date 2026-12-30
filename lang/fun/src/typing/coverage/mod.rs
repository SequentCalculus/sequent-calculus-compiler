use std::collections::HashMap;

use printer::tokens::DOT;
use printer::tokens::SEMI;
use printer::tokens::UNDERSCORE;
use printer::*;

use crate::syntax::{TypeArgs, TypeContext};
use crate::typing::Error;

use crate::{
    syntax::{
        Chirality, Clause, Name, Polarity, Ty, TypingContext, copatterns::Copattern,
        patterns::Pattern,
    },
    typing::SymbolTable,
};

/// A symbolic input and observation path not covered by the current matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageWitness {
    pub patterns: Vec<CoveragePattern>,
    pub tail: CoveragePath,
}

impl Print for CoverageWitness {
    /// Prints an uncovered pattern vector and observation path in readable form.
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        if self.patterns.is_empty() && self.tail.is_empty() {
            return alloc.text(UNDERSCORE);
        }
        if self.tail.is_empty() {
            return if self.patterns.len() == 1 {
                self.patterns[0].print(cfg, alloc)
            } else {
                self.patterns.print(cfg, alloc).parens()
            };
        }

        let printed_observations = self
            .tail
            .iter()
            .map(|observation| observation.print(cfg, alloc));

        let separator = alloc.text(DOT);
        let path = alloc.intersperse(printed_observations, separator);

        if self.patterns.is_empty() {
            return path;
        }

        let patterns = self.patterns.print(cfg, alloc);
        patterns
            .append(alloc.space())
            .append(alloc.text(SEMI))
            .append(alloc.space())
            .append(path)
            .parens()
    }
}

/// Summarizes missing coverage and redundant clauses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageReport {
    /// An optional exemplary missing clause.
    pub missing: Option<CoverageWitness>,
    /// Contains all indices of redundant clauses.
    pub redundant: Vec<usize>,
}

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

impl Print for CoveragePattern {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        match self {
            CoveragePattern::Wildcard => alloc.text(UNDERSCORE),
            CoveragePattern::Constructor { name, args } => {
                let args = if args.is_empty() {
                    alloc.nil()
                } else {
                    args.print(cfg, alloc).parens()
                };

                alloc.ctor(name).append(args.group())
            }
        }
    }
}

impl Print for CoverageObservation {
    /// Prints one destructor observation with its symbolic argument patterns.
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        let args = if self.args.is_empty() {
            alloc.nil()
        } else {
            self.args.print(cfg, alloc).parens()
        };

        alloc.dtor(&self.name).append(args.group())
    }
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

/// Searches for an uncovered symbolic input and observation path.
pub fn missing(
    matrix: &CoverageMatrix,
    omega: &CoverageTyping,
    rho: &CoverageReturn,
    symbol_table: &SymbolTable,
) -> Result<Option<CoverageWitness>, Error> {
    if omega.is_empty() {
        let coverage_path = missing_tail(matrix, rho, symbol_table)?;

        match coverage_path {
            Some(path) => {
                return Ok(Some(CoverageWitness {
                    patterns: vec![],
                    tail: path,
                }));
            }
            None => return Ok(None),
        }
    }

    if let Some((subject_type, remaining_omega)) = omega.split_first() {
        let head_names = head_constructors(matrix);

        match column_signature(subject_type, &head_names, symbol_table)? {
            ColumnSignature::NoConstructors => {
                let default_matrix = default_matrix(matrix);
                let new_omega = remaining_omega.to_vec();

                match missing(&default_matrix, &new_omega, rho, symbol_table)? {
                    None => return Ok(None),
                    Some(mut witness) => {
                        witness.patterns.insert(0, CoveragePattern::Wildcard);
                        return Ok(Some(witness));
                    }
                }
            }
            ColumnSignature::Complete { constructor_names } => match &subject_type.ty {
                Ty::Decl {
                    span,
                    name,
                    type_args,
                } => {
                    let type_name = name;

                    match symbol_table.type_templates.get(type_name) {
                        None => {
                            return Err(Error::Undefined {
                                span: *span,
                                name: type_name.clone(),
                            });
                        }
                        Some((polarity, type_context, _)) => match polarity {
                            Polarity::Codata => panic!("Constructor coverage requires a data type"),
                            Polarity::Data => {
                                let sub_map = type_substitution(type_context, type_args)?;

                                for constructor_name in &constructor_names {
                                    match symbol_table.ctor_templates.get(constructor_name) {
                                        None => {
                                            return Err(Error::Undefined {
                                                span: *span,
                                                name: constructor_name.clone(),
                                            });
                                        }
                                        Some(context) => {
                                            let constructor_context =
                                                context.clone().subst_ty(&sub_map);
                                            let arg_count = constructor_context.bindings.len();
                                            let branch_matrix = specialize_constructor(
                                                matrix,
                                                constructor_name,
                                                arg_count,
                                            );
                                            let mut branch_omega =
                                                subject_typing(&constructor_context);
                                            branch_omega.extend_from_slice(remaining_omega);

                                            if let Some(mut witness) = missing(
                                                &branch_matrix,
                                                &branch_omega,
                                                rho,
                                                symbol_table,
                                            )? {
                                                let remaining_patterns =
                                                    witness.patterns.split_off(arg_count);
                                                let mut missing_pat_vec =
                                                    vec![CoveragePattern::Constructor {
                                                        name: constructor_name.clone(),
                                                        args: witness.patterns,
                                                    }];
                                                missing_pat_vec.extend(remaining_patterns);

                                                return Ok(Some(CoverageWitness {
                                                    patterns: missing_pat_vec,
                                                    tail: witness.tail,
                                                }));
                                            }
                                        }
                                    }
                                }

                                return Ok(None);
                            }
                        },
                    }
                }
                Ty::I64 { .. } => panic!("Constructor heads require a declared data type"),
            },
            ColumnSignature::Incomplete { missing_name } => {
                let default_matrix = default_matrix(matrix);
                let new_omega = remaining_omega.to_vec();

                match missing(&default_matrix, &new_omega, rho, symbol_table)? {
                    None => return Ok(None),
                    Some(mut witness) => match symbol_table.ctor_templates.get(&missing_name) {
                        None => {
                            let span = match &subject_type.ty {
                                Ty::Decl { span, .. } => span,
                                Ty::I64 { span } => span,
                            };
                            return Err(Error::Undefined {
                                span: *span,
                                name: missing_name,
                            });
                        }
                        Some(context) => {
                            let arg_count = context.bindings.len();
                            let mut wild_patterns = vec![];
                            for _ in 0..arg_count {
                                wild_patterns.push(CoveragePattern::Wildcard);
                            }
                            let missing_pattern = CoveragePattern::Constructor {
                                name: missing_name,
                                args: wild_patterns,
                            };

                            witness.patterns.insert(0, missing_pattern);
                            return Ok(Some(witness));
                        }
                    },
                }
            }
        }
    }

    unreachable!("Empty subject typing was handled above")
}

/// Searches for an uncovered observation path after all pattern columns have been consumed.
/// Requires empty pattern vectors in every matrix row.
pub fn missing_tail(
    matrix: &CoverageMatrix,
    rho: &CoverageReturn,
    symbol_table: &SymbolTable,
) -> Result<Option<CoveragePath>, Error> {
    match rho {
        CoverageReturn::Done => {
            if matrix.is_empty() {
                Ok(Some(vec![]))
            } else {
                Ok(None)
            }
        }
        CoverageReturn::Codata(ty) => {
            if matrix.iter().any(|row| row.tail.is_empty()) {
                return Ok(None);
            }

            match ty {
                Ty::I64 { .. } => panic!("Codata coverage requires a declared codata type"),
                Ty::Decl {
                    span,
                    name,
                    type_args,
                } => match symbol_table.type_templates.get(name) {
                    None => Err(Error::Undefined {
                        span: *span,
                        name: name.clone(),
                    }),
                    Some((polarity, type_params, dtor_names)) => match polarity {
                        Polarity::Data => panic!("Codata coverage requires a codata type"),
                        Polarity::Codata => {
                            let sub_map = type_substitution(type_params, type_args)?;

                            for dtor in dtor_names {
                                match symbol_table.dtor_templates.get(dtor) {
                                    None => {
                                        return Err(Error::Undefined {
                                            span: *span,
                                            name: dtor.clone(),
                                        });
                                    }
                                    Some((context, dtor_ty)) => {
                                        let dtor_context = context.clone().subst_ty(&sub_map);
                                        let return_ty = dtor_ty.clone().subst_ty(&sub_map);

                                        let specialized_matrix =
                                            specialize_destructor(matrix, dtor);
                                        if specialized_matrix.is_empty() {
                                            let mut wild_patterns = vec![];
                                            for _ in 0..dtor_context.bindings.len() {
                                                wild_patterns.push(CoveragePattern::Wildcard);
                                            }
                                            return Ok(Some(vec![CoverageObservation {
                                                name: dtor.clone(),
                                                args: wild_patterns,
                                            }]));
                                        }

                                        let new_omega = subject_typing(&dtor_context);
                                        let new_rho = next_return(&return_ty, symbol_table)?;

                                        if let Some(witness) = missing(
                                            &specialized_matrix,
                                            &new_omega,
                                            &new_rho,
                                            symbol_table,
                                        )? {
                                            let mut observation_path = vec![CoverageObservation {
                                                name: dtor.clone(),
                                                args: witness.patterns,
                                            }];
                                            observation_path.extend(witness.tail);
                                            return Ok(Some(observation_path));
                                        }
                                    }
                                }
                            }

                            Ok(None)
                        }
                    },
                },
            }
        }
    }
}

fn type_substitution(
    type_params: &TypeContext,
    type_args: &TypeArgs,
) -> Result<HashMap<Name, Ty>, Error> {
    if type_params.bindings.len() != type_args.args.len() {
        return Err(Error::WrongNumberOfTypeArguments {
            span: type_args.span,
            expected: type_params.bindings.len(),
            got: type_args.args.len(),
        });
    }

    let mut sub_map = HashMap::new();

    for (name, ty) in type_params.bindings.iter().zip(type_args.args.iter()) {
        sub_map.insert(name.clone(), ty.clone());
    }

    Ok(sub_map)
}

/// Checks whether a candidate row covers a case not covered by the preceding rows.
pub fn useful(
    matrix: &CoverageMatrix,
    candidate_row: &CoverageRow,
    omega: &CoverageTyping,
    rho: &CoverageReturn,
    symbol_table: &SymbolTable,
) -> Result<bool, Error> {
    if omega.is_empty() {
        return useful_tail(matrix, &candidate_row.tail, rho, symbol_table);
    }

    let (subject_type, remaining_omega) = omega
        .split_first()
        .expect("Expected a subject after handling empty typing");
    let (candidate_pattern, remaining_patterns) = candidate_row
        .patterns
        .split_first()
        .expect("Candidate patterns must align with non-empty subject typing");

    match candidate_pattern {
        CoveragePattern::Wildcard => {
            let constructor_names = head_constructors(matrix);
            match column_signature(subject_type, &constructor_names, symbol_table)? {
                ColumnSignature::NoConstructors | ColumnSignature::Incomplete { .. } => {
                    let default_matrix = default_matrix(matrix);
                    let new_candidate_row = CoverageRow {
                        patterns: remaining_patterns.to_vec(),
                        tail: candidate_row.tail.clone(),
                    };

                    useful(
                        &default_matrix,
                        &new_candidate_row,
                        &remaining_omega.to_vec(),
                        rho,
                        symbol_table,
                    )
                }
                ColumnSignature::Complete { constructor_names } => {
                    let (type_span, type_name, type_args) = match &subject_type.ty {
                        Ty::I64 { .. } => {
                            panic!("Complete constructor list requires a declared data type")
                        }
                        Ty::Decl {
                            span,
                            name,
                            type_args,
                        } => (span, name, type_args),
                    };

                    let type_params = match symbol_table.type_templates.get(type_name) {
                        None => {
                            return Err(Error::Undefined {
                                span: *type_span,
                                name: type_name.clone(),
                            });
                        }
                        Some((polarity, type_context, _)) => match polarity {
                            Polarity::Codata => panic!("Constructor requires a data type"),
                            Polarity::Data => type_context,
                        },
                    };

                    let sub_map = type_substitution(type_params, type_args)?;

                    for constructor_name in &constructor_names {
                        let context_template =
                            match symbol_table.ctor_templates.get(constructor_name) {
                                None => {
                                    return Err(Error::Undefined {
                                        span: *type_span,
                                        name: constructor_name.clone(),
                                    });
                                }
                                Some(context) => context,
                            };

                        let constructor_context = context_template.clone().subst_ty(&sub_map);
                        let arg_count = constructor_context.bindings.len();
                        let branch_matrix =
                            specialize_constructor(matrix, constructor_name, arg_count);
                        let mut branch_patterns = vec![CoveragePattern::Wildcard; arg_count];
                        branch_patterns.extend_from_slice(remaining_patterns);
                        let branch_candidate = CoverageRow {
                            patterns: branch_patterns,
                            tail: candidate_row.tail.clone(),
                        };
                        let mut branch_omega = subject_typing(&constructor_context);
                        branch_omega.extend_from_slice(remaining_omega);

                        if useful(
                            &branch_matrix,
                            &branch_candidate,
                            &branch_omega,
                            rho,
                            symbol_table,
                        )? {
                            return Ok(true);
                        }
                    }

                    Ok(false)
                }
            }
        }
        CoveragePattern::Constructor {
            name: constructor_name,
            args,
        } => match subject_type.chi {
            Chirality::Cns => panic!("Constructor heads require a producer column"),
            Chirality::Prd => {
                let (type_span, type_name, type_args) = match &subject_type.ty {
                    Ty::I64 { .. } => panic!("A declared data type is expected"),
                    Ty::Decl {
                        span,
                        name,
                        type_args,
                    } => (span, name, type_args),
                };

                let type_params = match symbol_table.type_templates.get(type_name) {
                    None => {
                        return Err(Error::Undefined {
                            span: *type_span,
                            name: type_name.clone(),
                        });
                    }
                    Some((polarity, context, _)) => match polarity {
                        Polarity::Codata => panic!("Constructor coverage requires a data type"),
                        Polarity::Data => context,
                    },
                };

                let sub_map = type_substitution(type_params, type_args)?;

                let context_template = match symbol_table.ctor_templates.get(constructor_name) {
                    None => {
                        return Err(Error::Undefined {
                            span: *type_span,
                            name: constructor_name.clone(),
                        });
                    }
                    Some(context) => context,
                };

                let constructor_context = context_template.clone().subst_ty(&sub_map);
                let arg_count = constructor_context.bindings.len();

                let specialized_matrix =
                    specialize_constructor(matrix, constructor_name, arg_count);

                let mut next_patterns = args.clone();
                next_patterns.extend_from_slice(remaining_patterns);
                let next_candidate = CoverageRow {
                    patterns: next_patterns,
                    tail: candidate_row.tail.clone(),
                };

                let mut next_omega = subject_typing(&constructor_context);
                next_omega.extend_from_slice(remaining_omega);

                useful(
                    &specialized_matrix,
                    &next_candidate,
                    &next_omega,
                    rho,
                    symbol_table,
                )
            }
        },
    }
}

/// Checks whether a candidate observation path adds coverage after all pattern columns have been consumed.
pub fn useful_tail(
    matrix: &CoverageMatrix,
    candidate_tail: &[CoverageObservation],
    rho: &CoverageReturn,
    symbol_table: &SymbolTable,
) -> Result<bool, Error> {
    match rho {
        CoverageReturn::Done => Ok(matrix.is_empty()),
        CoverageReturn::Codata(ty) => {
            if matrix.iter().any(|row| row.tail.is_empty()) {
                return Ok(false);
            }

            match candidate_tail.split_first() {
                None => Ok(missing_tail(matrix, rho, symbol_table)?.is_some()),
                Some((observation, remaining_path)) => match ty {
                    Ty::I64 { .. } => panic!("Codata coverage requires a declared codata type"),
                    Ty::Decl {
                        span,
                        name,
                        type_args,
                    } => match symbol_table.type_templates.get(name) {
                        None => Err(Error::Undefined {
                            span: *span,
                            name: name.clone(),
                        }),
                        Some((polarity, type_params, _)) => match polarity {
                            Polarity::Data => panic!("Codata coverage requires a codata type"),
                            Polarity::Codata => {
                                let sub_map = type_substitution(type_params, type_args)?;

                                match symbol_table.dtor_templates.get(&observation.name) {
                                    None => Err(Error::Undefined {
                                        span: *span,
                                        name: observation.name.clone(),
                                    }),
                                    Some((context, ty)) => {
                                        let dtor_context = context.clone().subst_ty(&sub_map);
                                        let return_ty = ty.clone().subst_ty(&sub_map);
                                        let specialized_matrix =
                                            specialize_destructor(matrix, &observation.name);
                                        let next_candidate = CoverageRow {
                                            patterns: observation.args.clone(),
                                            tail: remaining_path.to_vec(),
                                        };
                                        let new_omega = subject_typing(&dtor_context);
                                        let new_rho = next_return(&return_ty, symbol_table)?;

                                        useful(
                                            &specialized_matrix,
                                            &next_candidate,
                                            &new_omega,
                                            &new_rho,
                                            symbol_table,
                                        )
                                    }
                                }
                            }
                        },
                    },
                },
            }
        }
    }
}

/// Checks exhaustiveness and identifies redundant rows in source order.
pub fn check_matrix(
    matrix: &CoverageMatrix,
    omega: &CoverageTyping,
    rho: &CoverageReturn,
    symbol_table: &SymbolTable,
) -> Result<CoverageReport, Error> {
    let mut previous_rows: CoverageMatrix = vec![];
    let mut redundant: Vec<usize> = vec![];

    for (idx, candidate_row) in matrix.iter().enumerate() {
        if !useful(&previous_rows, candidate_row, omega, rho, symbol_table)? {
            redundant.push(idx);
        }
        previous_rows.push(candidate_row.clone());
    }

    // Check exhaustiveness against the complete matrix.
    let missing_witness = missing(matrix, omega, rho, symbol_table)?;

    Ok(CoverageReport {
        missing: missing_witness,
        redundant,
    })
}

/// Checks coverage and redundancy of typed case clauses against the scrutinee type.
pub fn check_case_coverage(
    checked_clauses: &[Clause<Pattern>],
    scrutinee_ty: &Ty,
    symbol_table: &SymbolTable,
) -> Result<CoverageReport, Error> {
    let initial_matrix = initial_case_matrix(checked_clauses);
    let initial_omega = vec![CoverageSubjectType {
        chi: Chirality::Prd,
        ty: scrutinee_ty.clone(),
    }];
    let initial_rho = CoverageReturn::Done;

    check_matrix(&initial_matrix, &initial_omega, &initial_rho, symbol_table)
}

/// Checks coverage and redundancy of typed new clauses against the expected codata type.
pub fn check_new_coverage(
    checked_coclauses: &[Clause<Copattern>],
    expected_ty: &Ty,
    symbol_table: &SymbolTable,
) -> Result<CoverageReport, Error> {
    let initial_matrix = initial_new_matrix(checked_coclauses);
    let initial_omega: CoverageTyping = vec![];
    let initial_rho = CoverageReturn::Codata(expected_ty.clone());

    check_matrix(&initial_matrix, &initial_omega, &initial_rho, symbol_table)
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

    fn search_environment() -> SymbolTable {
        let program = parse_module(
            r#"
            data Nat { Zero, Succ(pred: Nat) }
            data Flag { Off, On }
            data Pair[A, B] { Pair(first: A, second: B) }
            codata Stream { head: Nat, tail: Stream }
            codata Fn[A, B] { apply(n: A): B }
        "#,
        )
        .expect("The search fixture must parse");

        build_symbol_table(&program).expect("The search fixture must have valid signatures")
    }

    fn prd_subject(ty: Ty) -> CoverageSubjectType {
        CoverageSubjectType {
            chi: Chirality::Prd,
            ty,
        }
    }

    fn stream_ty() -> Ty {
        Ty::mk_decl("Stream", TypeArgs::default())
    }

    fn function_ty() -> Ty {
        Ty::mk_decl("Fn", TypeArgs::mk(vec![nat(), stream_ty()]))
    }

    #[test]
    fn missing_done_base_cases_distinguish_a_witness_from_coverage() {
        let table = search_environment();
        let empty = vec![];
        let covered = vec![CoverageRow {
            patterns: vec![],
            tail: vec![],
        }];

        assert_eq!(
            missing_tail(&empty, &CoverageReturn::Done, &table).unwrap(),
            Some(vec![])
        );
        assert_eq!(
            missing_tail(&covered, &CoverageReturn::Done, &table).unwrap(),
            None
        );
        assert_eq!(
            missing(&empty, &vec![], &CoverageReturn::Done, &table).unwrap(),
            Some(CoverageWitness {
                patterns: vec![],
                tail: vec![],
            })
        );
        assert_eq!(
            missing(&covered, &vec![], &CoverageReturn::Done, &table).unwrap(),
            None
        );
    }

    #[test]
    fn missing_handles_wildcard_columns_and_empty_matrices() {
        let table = search_environment();
        let omega = vec![
            prd_subject(nat()),
            CoverageSubjectType {
                chi: Chirality::Cns,
                ty: nat(),
            },
        ];

        assert_eq!(
            missing(&vec![], &omega, &CoverageReturn::Done, &table).unwrap(),
            Some(CoverageWitness {
                patterns: vec![CoveragePattern::Wildcard, CoveragePattern::Wildcard],
                tail: vec![],
            })
        );

        let matrix = vec![CoverageRow {
            patterns: vec![CoveragePattern::Wildcard, CoveragePattern::Wildcard],
            tail: vec![],
        }];
        let original = matrix.clone();

        assert_eq!(
            missing(&matrix, &omega, &CoverageReturn::Done, &table).unwrap(),
            None
        );
        assert_eq!(matrix, original);
    }

    #[test]
    fn missing_incomplete_nat_columns_reconstruct_the_absent_constructor() {
        let table = search_environment();
        let omega = vec![prd_subject(nat())];

        for (present, absent) in [
            (
                con("Zero", vec![]),
                con("Succ", vec![CoveragePattern::Wildcard]),
            ),
            (
                con("Succ", vec![CoveragePattern::Wildcard]),
                con("Zero", vec![]),
            ),
        ] {
            let matrix = vec![CoverageRow {
                patterns: vec![present],
                tail: vec![],
            }];

            assert_eq!(
                missing(&matrix, &omega, &CoverageReturn::Done, &table).unwrap(),
                Some(CoverageWitness {
                    patterns: vec![absent],
                    tail: vec![],
                })
            );
        }
    }

    #[test]
    fn missing_incomplete_column_can_be_covered_by_a_wildcard_row() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![con("Zero", vec![])],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![CoveragePattern::Wildcard],
                tail: vec![],
            },
        ];
        let omega = vec![prd_subject(nat())];

        assert_eq!(
            missing(
                &matrix,
                &omega,
                &CoverageReturn::Done,
                &search_environment()
            )
            .unwrap(),
            None
        );
    }

    #[test]
    fn missing_wildcard_column_preserves_a_gap_in_the_remaining_columns() {
        let matrix = vec![CoverageRow {
            patterns: vec![CoveragePattern::Wildcard, con("Zero", vec![])],
            tail: vec![],
        }];
        let omega = vec![prd_subject(nat()), prd_subject(nat())];

        assert_eq!(
            missing(
                &matrix,
                &omega,
                &CoverageReturn::Done,
                &search_environment()
            )
            .unwrap(),
            Some(CoverageWitness {
                patterns: vec![
                    CoveragePattern::Wildcard,
                    con("Succ", vec![CoveragePattern::Wildcard])
                ],
                tail: vec![],
            })
        );
    }

    #[test]
    fn missing_incomplete_column_reconstructs_a_default_matrix_witness() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![con("Zero", vec![]), CoveragePattern::Wildcard],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![CoveragePattern::Wildcard, con("Zero", vec![])],
                tail: vec![],
            },
        ];
        let omega = vec![prd_subject(nat()), prd_subject(nat())];

        assert_eq!(
            missing(
                &matrix,
                &omega,
                &CoverageReturn::Done,
                &search_environment()
            )
            .unwrap(),
            Some(CoverageWitness {
                patterns: vec![
                    con("Succ", vec![CoveragePattern::Wildcard]),
                    con("Succ", vec![CoveragePattern::Wildcard])
                ],
                tail: vec![],
            })
        );
    }

    #[test]
    fn missing_checks_nested_patterns_even_when_outer_constructor_heads_are_complete() {
        let mut matrix = vec![
            CoverageRow {
                patterns: vec![con("Zero", vec![])],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![con("Succ", vec![con("Zero", vec![])])],
                tail: vec![],
            },
        ];
        let omega = vec![prd_subject(nat())];
        let table = search_environment();

        assert_eq!(
            missing(&matrix, &omega, &CoverageReturn::Done, &table).unwrap(),
            Some(CoverageWitness {
                patterns: vec![con(
                    "Succ",
                    vec![con("Succ", vec![CoveragePattern::Wildcard])]
                )],
                tail: vec![],
            })
        );

        matrix.push(CoverageRow {
            patterns: vec![con(
                "Succ",
                vec![con("Succ", vec![CoveragePattern::Wildcard])],
            )],
            tail: vec![],
        });

        assert_eq!(
            missing(&matrix, &omega, &CoverageReturn::Done, &table).unwrap(),
            None
        );
    }

    #[test]
    fn missing_folds_constructor_fields_without_losing_remaining_columns() {
        let pair = Ty::mk_decl("Pair", TypeArgs::mk(vec![nat(), nat()]));
        let matrix = vec![CoverageRow {
            patterns: vec![
                con("Pair", vec![con("Zero", vec![]), CoveragePattern::Wildcard]),
                CoveragePattern::Wildcard,
            ],
            tail: vec![],
        }];
        let original = matrix.clone();
        let omega = vec![prd_subject(pair), prd_subject(nat())];

        assert_eq!(
            missing(
                &matrix,
                &omega,
                &CoverageReturn::Done,
                &search_environment()
            )
            .unwrap(),
            Some(CoverageWitness {
                patterns: vec![
                    con(
                        "Pair",
                        vec![
                            con("Succ", vec![CoveragePattern::Wildcard]),
                            CoveragePattern::Wildcard
                        ]
                    ),
                    CoveragePattern::Wildcard
                ],
                tail: vec![],
            })
        );
        assert_eq!(matrix, original);
    }

    #[test]
    fn missing_reconstructs_nullary_constructors_before_remaining_columns() {
        let flag = Ty::mk_decl("Flag", TypeArgs::default());
        let matrix = vec![
            CoverageRow {
                patterns: vec![con("Off", vec![]), con("Zero", vec![])],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![con("On", vec![]), CoveragePattern::Wildcard],
                tail: vec![],
            },
        ];
        let omega = vec![prd_subject(flag), prd_subject(nat())];

        assert_eq!(
            missing(
                &matrix,
                &omega,
                &CoverageReturn::Done,
                &search_environment()
            )
            .unwrap(),
            Some(CoverageWitness {
                patterns: vec![
                    con("Off", vec![]),
                    con("Succ", vec![CoveragePattern::Wildcard])
                ],
                tail: vec![],
            })
        );
    }

    #[test]
    fn missing_substitutes_distinct_generic_constructor_field_types() {
        let flag = Ty::mk_decl("Flag", TypeArgs::default());
        let pair = Ty::mk_decl("Pair", TypeArgs::mk(vec![nat(), flag]));
        let matrix = vec![
            CoverageRow {
                patterns: vec![con("Pair", vec![con("Zero", vec![]), con("Off", vec![])])],
                tail: vec![],
            },
            CoverageRow {
                patterns: vec![con(
                    "Pair",
                    vec![
                        con("Succ", vec![CoveragePattern::Wildcard]),
                        CoveragePattern::Wildcard,
                    ],
                )],
                tail: vec![],
            },
        ];
        let omega = vec![prd_subject(pair)];
        let table = search_environment();
        let original = table.clone();

        assert!(table.types.is_empty());

        assert_eq!(
            missing(&matrix, &omega, &CoverageReturn::Done, &table).unwrap(),
            Some(CoverageWitness {
                patterns: vec![con("Pair", vec![con("Zero", vec![]), con("On", vec![])])],
                tail: vec![],
            })
        );
        assert_eq!(table, original);
    }

    #[test]
    fn missing_tail_finds_an_unhandled_destructor_in_declaration_order() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(stream_ty());

        assert_eq!(
            missing_tail(&vec![], &rho, &table).unwrap(),
            Some(vec![obs("head", vec![])])
        );

        let matrix = vec![CoverageRow {
            patterns: vec![],
            tail: vec![obs("head", vec![])],
        }];

        assert_eq!(
            missing_tail(&matrix, &rho, &table).unwrap(),
            Some(vec![obs("tail", vec![])])
        );
    }

    #[test]
    fn missing_tail_reconstructs_a_deeper_observation_gap() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("tail", vec![]), obs("head", vec![])],
            },
        ];

        assert_eq!(
            missing_tail(
                &matrix,
                &CoverageReturn::Codata(stream_ty()),
                &search_environment()
            )
            .unwrap(),
            Some(vec![obs("tail", vec![]), obs("tail", vec![])])
        );
    }

    #[test]
    fn missing_tail_accepts_a_stream_with_all_destructors() {
        let matrix = vec![
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("tail", vec![])],
            },
        ];

        assert_eq!(
            missing_tail(
                &matrix,
                &CoverageReturn::Codata(stream_ty()),
                &search_environment()
            )
            .unwrap(),
            None
        );
    }

    #[test]
    fn missing_outer_wildcard_covers_observations_in_either_clause_order() {
        let mut matrix = vec![
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("apply", vec![con("Zero", vec![])]), obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![],
            },
        ];
        let rho = CoverageReturn::Codata(function_ty());
        let table = search_environment();

        for _ in 0..2 {
            assert_eq!(missing(&matrix, &vec![], &rho, &table).unwrap(), None);
            matrix.reverse();
        }
    }

    #[test]
    fn missing_tail_accepts_short_clauses_alongside_longer_paths_in_either_order() {
        let mut matrix = vec![
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("apply", vec![con("Zero", vec![])]), obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![
                    obs("apply", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                    obs("head", vec![]),
                ],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("apply", vec![CoveragePattern::Wildcard])],
            },
        ];
        let table = search_environment();
        let rho = CoverageReturn::Codata(function_ty());

        for _ in 0..2 {
            assert_eq!(missing_tail(&matrix, &rho, &table).unwrap(), None);
            matrix.reverse();
        }
    }

    #[test]
    fn missing_tail_substitutes_generic_arguments_and_returns_and_reconstructs_the_path() {
        let mut matrix = vec![
            CoverageRow {
                patterns: vec![],
                tail: vec![obs("apply", vec![con("Zero", vec![])]), obs("head", vec![])],
            },
            CoverageRow {
                patterns: vec![],
                tail: vec![
                    obs("apply", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                    obs("head", vec![]),
                ],
            },
        ];
        let rho = CoverageReturn::Codata(function_ty());
        let table = search_environment();
        let original = table.clone();

        assert_eq!(
            missing_tail(&matrix, &rho, &table).unwrap(),
            Some(vec![
                obs("apply", vec![con("Zero", vec![])]),
                obs("tail", vec![])
            ])
        );

        matrix.push(CoverageRow {
            patterns: vec![],
            tail: vec![
                obs("apply", vec![CoveragePattern::Wildcard]),
                obs("tail", vec![]),
            ],
        });

        assert_eq!(missing_tail(&matrix, &rho, &table).unwrap(), None);
        assert_eq!(table, original);
    }

    #[test]
    fn missing_tail_reports_an_unknown_codata_type() {
        let span = miette::SourceSpan::from(5..10);
        let rho = CoverageReturn::Codata(Ty::Decl {
            span: Some(span),
            name: "Missing".to_owned(),
            type_args: TypeArgs::default(),
        });

        let error = missing_tail(&vec![], &rho, &search_environment()).unwrap_err();

        assert!(
            matches!(error, Error::Undefined { span: Some(found_span), name }
                if found_span == span && name == "Missing")
        );
    }

    #[test]
    fn missing_reports_a_missing_constructor_template_as_an_error() {
        let mut table = search_environment();
        table.ctor_templates.remove("Succ");

        let matrix = vec![CoverageRow {
            patterns: vec![con("Zero", vec![])],
            tail: vec![],
        }];
        let omega = vec![prd_subject(nat())];

        let error = missing(&matrix, &omega, &CoverageReturn::Done, &table).unwrap_err();

        assert!(matches!(error, Error::Undefined { name, .. } if name == "Succ"));
    }

    #[test]
    fn missing_tail_reports_a_missing_destructor_template_as_an_error() {
        let mut table = search_environment();
        table.dtor_templates.remove("head");

        let error =
            missing_tail(&vec![], &CoverageReturn::Codata(stream_ty()), &table).unwrap_err();

        assert!(matches!(error, Error::Undefined { name, .. } if name == "head"));
    }

    #[test]
    fn missing_tail_reports_wrong_type_argument_arity() {
        let rho = CoverageReturn::Codata(Ty::mk_decl("Fn", TypeArgs::mk(vec![nat()])));

        let error = missing_tail(&vec![], &rho, &search_environment()).unwrap_err();

        assert!(matches!(
            error,
            Error::WrongNumberOfTypeArguments {
                expected: 2,
                got: 1,
                ..
            }
        ));
    }

    fn usefulness_row(patterns: Vec<CoveragePattern>, tail: CoveragePath) -> CoverageRow {
        CoverageRow { patterns, tail }
    }

    #[test]
    fn useful_done_base_cases_and_empty_typing_agree() {
        let table = search_environment();
        let candidate = usefulness_row(vec![], vec![]);

        for (matrix, expected) in [(vec![], true), (vec![candidate.clone()], false)] {
            assert_eq!(
                useful_tail(&matrix, &[], &CoverageReturn::Done, &table).unwrap(),
                expected
            );
            assert_eq!(
                useful(&matrix, &candidate, &vec![], &CoverageReturn::Done, &table).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn useful_accepts_an_uncovered_vector_of_opaque_wildcards() {
        let table = search_environment();
        let omega = vec![
            prd_subject(Ty::I64 { span: None }),
            CoverageSubjectType {
                chi: Chirality::Cns,
                ty: nat(),
            },
        ];
        let candidate = usefulness_row(vec![CoveragePattern::Wildcard; 2], vec![]);

        assert!(useful(&vec![], &candidate, &omega, &CoverageReturn::Done, &table).unwrap());
        assert!(
            !useful(
                &vec![candidate.clone()],
                &candidate,
                &omega,
                &CoverageReturn::Done,
                &table
            )
            .unwrap()
        );
    }

    #[test]
    fn useful_rejects_patterns_shadowed_by_an_earlier_wildcard() {
        let table = search_environment();
        let omega = vec![prd_subject(nat())];
        let matrix = vec![usefulness_row(vec![CoveragePattern::Wildcard], vec![])];

        for pattern in [
            CoveragePattern::Wildcard,
            con("Zero", vec![]),
            con("Succ", vec![CoveragePattern::Wildcard]),
        ] {
            let candidate = usefulness_row(vec![pattern], vec![]);
            assert!(!useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap());
        }
    }

    #[test]
    fn useful_incomplete_columns_keep_constraints_in_remaining_columns() {
        let table = search_environment();
        let omega = vec![prd_subject(nat()), prd_subject(nat())];
        let mut matrix = vec![usefulness_row(
            vec![con("Zero", vec![]), CoveragePattern::Wildcard],
            vec![],
        )];
        let candidate =
            usefulness_row(vec![CoveragePattern::Wildcard, con("Zero", vec![])], vec![]);

        assert!(useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap());

        matrix.push(candidate.clone());
        assert!(!useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap());

        let other = usefulness_row(
            vec![
                CoveragePattern::Wildcard,
                con("Succ", vec![CoveragePattern::Wildcard]),
            ],
            vec![],
        );
        assert!(useful(&matrix, &other, &omega, &CoverageReturn::Done, &table).unwrap());
    }

    #[test]
    fn useful_complete_columns_continue_to_a_later_constructor_with_a_gap() {
        let table = search_environment();
        let omega = vec![prd_subject(nat())];
        let mut matrix = vec![
            usefulness_row(vec![con("Zero", vec![])], vec![]),
            usefulness_row(vec![con("Succ", vec![con("Zero", vec![])])], vec![]),
        ];
        let candidate = usefulness_row(vec![CoveragePattern::Wildcard], vec![]);

        assert!(useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap());

        matrix.push(usefulness_row(
            vec![con(
                "Succ",
                vec![con("Succ", vec![CoveragePattern::Wildcard])],
            )],
            vec![],
        ));
        assert!(!useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap());
    }

    #[test]
    fn useful_rejects_a_wildcard_after_complete_nat_coverage() {
        let table = search_environment();
        let omega = vec![prd_subject(nat())];
        let matrix = vec![
            usefulness_row(vec![con("Zero", vec![])], vec![]),
            usefulness_row(vec![con("Succ", vec![CoveragePattern::Wildcard])], vec![]),
        ];
        let candidate = usefulness_row(vec![CoveragePattern::Wildcard], vec![]);

        assert!(!useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap());
    }

    #[test]
    fn useful_distinguishes_nested_constructor_candidates() {
        let table = search_environment();
        let omega = vec![prd_subject(nat())];
        let matrix = vec![usefulness_row(
            vec![con("Succ", vec![con("Zero", vec![])])],
            vec![],
        )];

        for (pattern, expected) in [
            (con("Succ", vec![con("Zero", vec![])]), false),
            (
                con("Succ", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                true,
            ),
            (con("Zero", vec![]), true),
        ] {
            let candidate = usefulness_row(vec![pattern], vec![]);
            assert_eq!(
                useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn useful_preserves_remaining_columns_in_constructor_and_complete_wildcard_branches() {
        let table = search_environment();
        let omega = vec![prd_subject(nat()), prd_subject(nat())];
        let matrix = vec![
            usefulness_row(vec![con("Zero", vec![]), con("Zero", vec![])], vec![]),
            usefulness_row(
                vec![
                    con("Succ", vec![CoveragePattern::Wildcard]),
                    CoveragePattern::Wildcard,
                ],
                vec![],
            ),
        ];

        for (patterns, expected) in [
            (
                vec![
                    con("Zero", vec![]),
                    con("Succ", vec![CoveragePattern::Wildcard]),
                ],
                true,
            ),
            (vec![con("Zero", vec![]), con("Zero", vec![])], false),
            (
                vec![
                    CoveragePattern::Wildcard,
                    con("Succ", vec![CoveragePattern::Wildcard]),
                ],
                true,
            ),
            (vec![CoveragePattern::Wildcard, con("Zero", vec![])], false),
        ] {
            let candidate = usefulness_row(patterns, vec![]);
            assert_eq!(
                useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn useful_substitutes_distinct_generic_constructor_fields_without_mutation() {
        let table = search_environment();
        let original_table = table.clone();
        let pair_ty = Ty::mk_decl(
            "Pair",
            TypeArgs::mk(vec![nat(), Ty::mk_decl("Flag", TypeArgs::default())]),
        );
        let omega = vec![prd_subject(pair_ty)];
        let mut matrix = vec![
            usefulness_row(
                vec![con("Pair", vec![con("Zero", vec![]), con("Off", vec![])])],
                vec![],
            ),
            usefulness_row(
                vec![con(
                    "Pair",
                    vec![
                        con("Succ", vec![CoveragePattern::Wildcard]),
                        CoveragePattern::Wildcard,
                    ],
                )],
                vec![],
            ),
        ];
        let original_matrix = matrix.clone();
        let wildcard_candidate = usefulness_row(vec![CoveragePattern::Wildcard], vec![]);
        let original_candidate = wildcard_candidate.clone();

        assert!(table.types.is_empty());
        for (pattern, expected) in [
            (
                con("Pair", vec![con("Zero", vec![]), con("Off", vec![])]),
                false,
            ),
            (
                con("Pair", vec![con("Zero", vec![]), con("On", vec![])]),
                true,
            ),
            (CoveragePattern::Wildcard, true),
        ] {
            let candidate = usefulness_row(vec![pattern], vec![]);
            assert_eq!(
                useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap(),
                expected
            );
        }
        assert_eq!(matrix, original_matrix);

        matrix.push(usefulness_row(
            vec![con("Pair", vec![con("Zero", vec![]), con("On", vec![])])],
            vec![],
        ));
        assert!(
            !useful(
                &matrix,
                &wildcard_candidate,
                &omega,
                &CoverageReturn::Done,
                &table
            )
            .unwrap()
        );
        assert_eq!(wildcard_candidate, original_candidate);
        assert_eq!(table, original_table);
    }

    #[test]
    fn useful_preserves_the_candidate_tail_through_pattern_specialization() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(stream_ty());
        let omega = vec![prd_subject(nat())];
        let matrix = vec![
            usefulness_row(vec![con("Zero", vec![])], vec![obs("head", vec![])]),
            usefulness_row(
                vec![con("Succ", vec![CoveragePattern::Wildcard])],
                vec![obs("head", vec![])],
            ),
        ];

        for pattern in [CoveragePattern::Wildcard, con("Zero", vec![])] {
            for (tail, expected) in [
                (vec![obs("head", vec![])], false),
                (vec![obs("tail", vec![])], true),
            ] {
                let candidate = usefulness_row(vec![pattern.clone()], tail);
                assert_eq!(
                    useful(&matrix, &candidate, &omega, &rho, &table).unwrap(),
                    expected
                );
            }
        }
    }

    #[test]
    fn useful_reports_an_unknown_constructor_subject_type() {
        let table = search_environment();
        let span = miette::SourceSpan::from(5..10);
        let omega = vec![prd_subject(Ty::Decl {
            span: Some(span),
            name: "Missing".to_owned(),
            type_args: TypeArgs::default(),
        })];
        let candidate = usefulness_row(vec![con("Zero", vec![])], vec![]);

        let error = useful(&vec![], &candidate, &omega, &CoverageReturn::Done, &table).unwrap_err();
        assert!(matches!(error, Error::Undefined { span: Some(found), name }
            if found == span && name == "Missing"));
    }

    #[test]
    fn useful_propagates_missing_constructor_templates_in_both_candidate_branches() {
        let mut table = search_environment();
        table.ctor_templates.remove("Succ");
        let omega = vec![prd_subject(nat())];
        let matrix = vec![
            usefulness_row(vec![con("Zero", vec![])], vec![]),
            usefulness_row(vec![con("Succ", vec![CoveragePattern::Wildcard])], vec![]),
        ];

        for pattern in [
            con("Succ", vec![CoveragePattern::Wildcard]),
            CoveragePattern::Wildcard,
        ] {
            let candidate = usefulness_row(vec![pattern], vec![]);
            let error =
                useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap_err();
            assert!(matches!(error, Error::Undefined { name, .. } if name == "Succ"));
        }
    }

    #[test]
    fn useful_reports_wrong_type_argument_arity_in_both_candidate_branches() {
        let table = search_environment();
        let omega = vec![prd_subject(Ty::mk_decl("Pair", TypeArgs::mk(vec![nat()])))];
        let pair_pattern = con("Pair", vec![CoveragePattern::Wildcard; 2]);
        let matrix = vec![usefulness_row(vec![pair_pattern.clone()], vec![])];

        for pattern in [pair_pattern, CoveragePattern::Wildcard] {
            let candidate = usefulness_row(vec![pattern], vec![]);
            let error =
                useful(&matrix, &candidate, &omega, &CoverageReturn::Done, &table).unwrap_err();
            assert!(matches!(
                error,
                Error::WrongNumberOfTypeArguments {
                    expected: 2,
                    got: 1,
                    ..
                }
            ));
        }
    }

    #[test]
    fn useful_tail_accepts_uncovered_observations_and_the_outer_wildcard() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(stream_ty());

        for tail in [
            vec![],
            vec![obs("head", vec![])],
            vec![obs("tail", vec![]), obs("head", vec![])],
        ] {
            assert!(useful_tail(&vec![], &tail, &rho, &table).unwrap());
        }
    }

    #[test]
    fn useful_tail_rejects_every_candidate_after_an_outer_wildcard() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(stream_ty());
        let matrix = vec![usefulness_row(vec![], vec![])];

        for tail in [
            vec![],
            vec![obs("head", vec![])],
            vec![obs("tail", vec![]), obs("head", vec![])],
        ] {
            assert!(!useful_tail(&matrix, &tail, &rho, &table).unwrap());
        }
    }

    #[test]
    fn useful_tail_distinguishes_duplicate_and_different_observations() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(stream_ty());
        let matrix = vec![usefulness_row(vec![], vec![obs("head", vec![])])];

        assert!(!useful_tail(&matrix, &[obs("head", vec![])], &rho, &table).unwrap());
        assert!(useful_tail(&matrix, &[obs("tail", vec![])], &rho, &table).unwrap());
    }

    #[test]
    fn useful_tail_short_clauses_shadow_only_their_own_observation_prefix() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(stream_ty());
        let matrix = vec![usefulness_row(vec![], vec![obs("tail", vec![])])];

        for (tail, expected) in [
            (vec![obs("tail", vec![])], false),
            (vec![obs("tail", vec![]), obs("head", vec![])], false),
            (vec![obs("head", vec![])], true),
        ] {
            assert_eq!(useful_tail(&matrix, &tail, &rho, &table).unwrap(), expected);
        }
    }

    #[test]
    fn useful_tail_follows_nested_paths_until_they_diverge() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(stream_ty());
        let matrix = vec![usefulness_row(
            vec![],
            vec![obs("tail", vec![]), obs("head", vec![])],
        )];

        assert!(
            !useful_tail(
                &matrix,
                &[obs("tail", vec![]), obs("head", vec![])],
                &rho,
                &table
            )
            .unwrap()
        );
        assert!(
            useful_tail(
                &matrix,
                &[
                    obs("tail", vec![]),
                    obs("tail", vec![]),
                    obs("head", vec![])
                ],
                &rho,
                &table
            )
            .unwrap()
        );
        assert!(useful_tail(&matrix, &[obs("tail", vec![])], &rho, &table).unwrap());
    }

    #[test]
    fn useful_tail_short_candidate_adds_coverage_after_longer_generic_paths() {
        let table = search_environment();
        let original_table = table.clone();
        let rho = CoverageReturn::Codata(function_ty());
        let mut matrix = vec![
            usefulness_row(
                vec![],
                vec![obs("apply", vec![con("Zero", vec![])]), obs("head", vec![])],
            ),
            usefulness_row(
                vec![],
                vec![
                    obs("apply", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                    obs("head", vec![]),
                ],
            ),
        ];
        let short = vec![obs("apply", vec![CoveragePattern::Wildcard])];
        let head = vec![
            obs("apply", vec![CoveragePattern::Wildcard]),
            obs("head", vec![]),
        ];
        let tail = vec![
            obs("apply", vec![CoveragePattern::Wildcard]),
            obs("tail", vec![]),
        ];

        assert!(table.types.is_empty());
        assert!(useful_tail(&matrix, &short, &rho, &table).unwrap());
        assert!(!useful_tail(&matrix, &head, &rho, &table).unwrap());
        assert!(useful_tail(&matrix, &tail, &rho, &table).unwrap());

        matrix.push(usefulness_row(vec![], tail));
        assert!(!useful_tail(&matrix, &short, &rho, &table).unwrap());
        assert_eq!(table, original_table);
    }

    #[test]
    fn useful_tail_short_clauses_respect_argument_patterns() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(function_ty());
        let matrix = vec![usefulness_row(
            vec![],
            vec![obs("apply", vec![con("Zero", vec![])])],
        )];

        for (argument, expected) in [
            (con("Zero", vec![]), false),
            (con("Succ", vec![CoveragePattern::Wildcard]), true),
            (CoveragePattern::Wildcard, true),
        ] {
            let tail = vec![obs("apply", vec![argument]), obs("head", vec![])];
            assert_eq!(useful_tail(&matrix, &tail, &rho, &table).unwrap(), expected);
        }
    }

    #[test]
    fn useful_tail_outer_wildcard_is_useful_exactly_when_coverage_is_incomplete() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(stream_ty());
        let mut matrix = vec![usefulness_row(vec![], vec![obs("head", vec![])])];

        assert!(useful_tail(&matrix, &[], &rho, &table).unwrap());
        matrix.push(usefulness_row(vec![], vec![obs("tail", vec![])]));
        assert!(!useful_tail(&matrix, &[], &rho, &table).unwrap());
    }

    #[test]
    fn useful_tail_reports_an_unknown_codata_type() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(Ty::mk_decl("Missing", TypeArgs::default()));

        let error = useful_tail(&vec![], &[obs("head", vec![])], &rho, &table).unwrap_err();
        assert!(matches!(error, Error::Undefined { name, .. } if name == "Missing"));
    }

    #[test]
    fn useful_tail_reports_a_missing_destructor_template() {
        let mut table = search_environment();
        table.dtor_templates.remove("head");
        let rho = CoverageReturn::Codata(stream_ty());

        let error = useful_tail(&vec![], &[obs("head", vec![])], &rho, &table).unwrap_err();
        assert!(matches!(error, Error::Undefined { name, .. } if name == "head"));
    }

    #[test]
    fn useful_tail_reports_wrong_type_argument_arity() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(Ty::mk_decl("Fn", TypeArgs::mk(vec![nat()])));
        let candidate = vec![obs("apply", vec![CoveragePattern::Wildcard])];

        let error = useful_tail(&vec![], &candidate, &rho, &table).unwrap_err();
        assert!(matches!(
            error,
            Error::WrongNumberOfTypeArguments {
                expected: 2,
                got: 1,
                ..
            }
        ));
    }

    #[test]
    fn check_matrix_empty_done_problem_has_a_missing_empty_row() {
        let report = check_matrix(
            &vec![],
            &vec![],
            &CoverageReturn::Done,
            &search_environment(),
        )
        .unwrap();

        assert_eq!(
            report,
            CoverageReport {
                missing: Some(CoverageWitness {
                    patterns: vec![],
                    tail: vec![]
                }),
                redundant: vec![],
            }
        );
    }

    #[test]
    fn check_matrix_empty_nat_problem_reports_an_uncovered_subject() {
        let report = check_matrix(
            &vec![],
            &vec![prd_subject(nat())],
            &CoverageReturn::Done,
            &search_environment(),
        )
        .unwrap();

        assert_eq!(
            report,
            CoverageReport {
                missing: Some(CoverageWitness {
                    patterns: vec![CoveragePattern::Wildcard],
                    tail: vec![],
                }),
                redundant: vec![],
            }
        );
    }

    #[test]
    fn check_matrix_accepts_complete_nat_coverage_without_mutating_inputs() {
        let matrix = vec![
            usefulness_row(vec![con("Zero", vec![])], vec![]),
            usefulness_row(vec![con("Succ", vec![CoveragePattern::Wildcard])], vec![]),
        ];
        let omega = vec![prd_subject(nat())];
        let rho = CoverageReturn::Done;
        let table = search_environment();
        let original_matrix = matrix.clone();
        let original_omega = omega.clone();
        let original_rho = rho.clone();
        let original_table = table.clone();

        assert_eq!(
            check_matrix(&matrix, &omega, &rho, &table).unwrap(),
            CoverageReport {
                missing: None,
                redundant: vec![],
            }
        );
        assert_eq!(matrix, original_matrix);
        assert_eq!(omega, original_omega);
        assert_eq!(rho, original_rho);
        assert_eq!(table, original_table);
    }

    #[test]
    fn check_matrix_collects_nonconsecutive_zero_based_redundant_indices() {
        let zero = usefulness_row(vec![con("Zero", vec![])], vec![]);
        let matrix = vec![
            zero.clone(),
            zero.clone(),
            usefulness_row(vec![con("Succ", vec![CoveragePattern::Wildcard])], vec![]),
            zero,
            usefulness_row(vec![con("Succ", vec![con("Zero", vec![])])], vec![]),
        ];

        let report = check_matrix(
            &matrix,
            &vec![prd_subject(nat())],
            &CoverageReturn::Done,
            &search_environment(),
        )
        .unwrap();

        assert_eq!(
            report,
            CoverageReport {
                missing: None,
                redundant: vec![1, 3, 4]
            }
        );
    }

    #[test]
    fn check_matrix_can_report_a_gap_and_redundancy_together() {
        let zero = usefulness_row(vec![con("Zero", vec![])], vec![]);
        let matrix = vec![zero.clone(), zero];

        let report = check_matrix(
            &matrix,
            &vec![prd_subject(nat())],
            &CoverageReturn::Done,
            &search_environment(),
        )
        .unwrap();

        assert_eq!(
            report,
            CoverageReport {
                missing: Some(CoverageWitness {
                    patterns: vec![con("Succ", vec![CoveragePattern::Wildcard])],
                    tail: vec![],
                }),
                redundant: vec![1],
            }
        );
    }

    #[test]
    fn check_matrix_pattern_order_changes_redundancy_but_not_exhaustiveness() {
        let table = search_environment();
        let omega = vec![prd_subject(nat())];
        let wildcard = usefulness_row(vec![CoveragePattern::Wildcard], vec![]);
        let zero = usefulness_row(vec![con("Zero", vec![])], vec![]);

        for (matrix, redundant) in [
            (vec![wildcard.clone(), zero.clone()], vec![1]),
            (vec![zero, wildcard], vec![]),
        ] {
            assert_eq!(
                check_matrix(&matrix, &omega, &CoverageReturn::Done, &table).unwrap(),
                CoverageReport {
                    missing: None,
                    redundant
                },
            );
        }
    }

    #[test]
    fn check_matrix_detects_nested_gaps_and_keeps_redundancy_after_filling_them() {
        let table = search_environment();
        let omega = vec![prd_subject(nat())];
        let succ_zero = usefulness_row(vec![con("Succ", vec![con("Zero", vec![])])], vec![]);
        let mut matrix = vec![
            usefulness_row(vec![con("Zero", vec![])], vec![]),
            succ_zero.clone(),
            succ_zero,
        ];

        assert_eq!(
            check_matrix(&matrix, &omega, &CoverageReturn::Done, &table).unwrap(),
            CoverageReport {
                missing: Some(CoverageWitness {
                    patterns: vec![con(
                        "Succ",
                        vec![con("Succ", vec![CoveragePattern::Wildcard])]
                    )],
                    tail: vec![],
                }),
                redundant: vec![2],
            },
        );

        matrix.push(usefulness_row(
            vec![con(
                "Succ",
                vec![con("Succ", vec![CoveragePattern::Wildcard])],
            )],
            vec![],
        ));
        assert_eq!(
            check_matrix(&matrix, &omega, &CoverageReturn::Done, &table).unwrap(),
            CoverageReport {
                missing: None,
                redundant: vec![2]
            },
        );
    }

    #[test]
    fn check_matrix_empty_stream_problem_reports_a_missing_observation() {
        let report = check_matrix(
            &vec![],
            &vec![],
            &CoverageReturn::Codata(stream_ty()),
            &search_environment(),
        )
        .unwrap();

        assert_eq!(
            report,
            CoverageReport {
                missing: Some(CoverageWitness {
                    patterns: vec![],
                    tail: vec![obs("head", vec![])]
                }),
                redundant: vec![],
            }
        );
    }

    #[test]
    fn check_matrix_short_path_shadows_extensions_but_not_other_observations() {
        let matrix = vec![
            usefulness_row(vec![], vec![obs("tail", vec![])]),
            usefulness_row(vec![], vec![obs("tail", vec![]), obs("head", vec![])]),
            usefulness_row(vec![], vec![obs("head", vec![])]),
        ];

        let report = check_matrix(
            &matrix,
            &vec![],
            &CoverageReturn::Codata(stream_ty()),
            &search_environment(),
        )
        .unwrap();

        assert_eq!(
            report,
            CoverageReport {
                missing: None,
                redundant: vec![1]
            }
        );
    }

    #[test]
    fn check_matrix_outer_wildcard_order_changes_copattern_redundancy() {
        let table = search_environment();
        let rho = CoverageReturn::Codata(stream_ty());
        let wildcard = usefulness_row(vec![], vec![]);
        let head = usefulness_row(vec![], vec![obs("head", vec![])]);
        let tail = usefulness_row(vec![], vec![obs("tail", vec![])]);

        for (matrix, redundant) in [
            (
                vec![wildcard.clone(), head.clone(), tail.clone()],
                vec![1, 2],
            ),
            (vec![head, wildcard.clone(), tail], vec![2]),
            (vec![wildcard.clone(), wildcard], vec![1]),
        ] {
            assert_eq!(
                check_matrix(&matrix, &vec![], &rho, &table).unwrap(),
                CoverageReport {
                    missing: None,
                    redundant
                },
            );
        }
    }

    #[test]
    fn check_matrix_outer_wildcard_is_redundant_after_complete_observations() {
        let matrix = vec![
            usefulness_row(vec![], vec![obs("head", vec![])]),
            usefulness_row(vec![], vec![obs("tail", vec![])]),
            usefulness_row(vec![], vec![]),
        ];

        let report = check_matrix(
            &matrix,
            &vec![],
            &CoverageReturn::Codata(stream_ty()),
            &search_environment(),
        )
        .unwrap();

        assert_eq!(
            report,
            CoverageReport {
                missing: None,
                redundant: vec![2]
            }
        );
    }

    #[test]
    fn check_matrix_short_clause_after_specific_paths_is_useful_but_shadows_them_when_first() {
        let table = search_environment();
        let original_table = table.clone();
        let rho = CoverageReturn::Codata(function_ty());
        let zero_head = usefulness_row(
            vec![],
            vec![obs("apply", vec![con("Zero", vec![])]), obs("head", vec![])],
        );
        let succ_head = usefulness_row(
            vec![],
            vec![
                obs("apply", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                obs("head", vec![]),
            ],
        );
        let short = usefulness_row(vec![], vec![obs("apply", vec![CoveragePattern::Wildcard])]);

        assert!(table.types.is_empty());
        for (matrix, redundant) in [
            (
                vec![zero_head.clone(), succ_head.clone(), short.clone()],
                vec![],
            ),
            (vec![short, zero_head, succ_head], vec![1, 2]),
        ] {
            assert_eq!(
                check_matrix(&matrix, &vec![], &rho, &table).unwrap(),
                CoverageReport {
                    missing: None,
                    redundant
                },
            );
        }
        assert_eq!(table, original_table);
    }

    #[test]
    fn check_matrix_short_clause_shadowing_respects_destructor_arguments() {
        let matrix = vec![
            usefulness_row(vec![], vec![obs("apply", vec![con("Zero", vec![])])]),
            usefulness_row(
                vec![],
                vec![obs("apply", vec![con("Zero", vec![])]), obs("head", vec![])],
            ),
            usefulness_row(
                vec![],
                vec![
                    obs("apply", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                    obs("head", vec![]),
                ],
            ),
            usefulness_row(
                vec![],
                vec![
                    obs("apply", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                    obs("tail", vec![]),
                ],
            ),
        ];

        let report = check_matrix(
            &matrix,
            &vec![],
            &CoverageReturn::Codata(function_ty()),
            &search_environment(),
        )
        .unwrap();

        assert_eq!(
            report,
            CoverageReport {
                missing: None,
                redundant: vec![1]
            }
        );
    }

    #[test]
    fn check_matrix_propagates_errors_from_usefulness_checks() {
        let mut table = search_environment();
        table.ctor_templates.remove("Succ");
        let matrix = vec![usefulness_row(
            vec![con("Succ", vec![CoveragePattern::Wildcard])],
            vec![],
        )];

        let error = check_matrix(
            &matrix,
            &vec![prd_subject(nat())],
            &CoverageReturn::Done,
            &table,
        )
        .unwrap_err();

        assert!(matches!(error, Error::Undefined { name, .. } if name == "Succ"));
    }

    #[test]
    fn check_matrix_propagates_errors_from_the_final_exhaustiveness_check() {
        let mut table = search_environment();
        table.dtor_templates.remove("tail");
        let matrix = vec![usefulness_row(vec![], vec![obs("head", vec![])])];

        let error = check_matrix(
            &matrix,
            &vec![],
            &CoverageReturn::Codata(stream_ty()),
            &table,
        )
        .unwrap_err();

        assert!(matches!(error, Error::Undefined { name, .. } if name == "tail"));
    }

    #[test]
    fn coverage_pattern_prints_wildcards_and_recursive_constructors() {
        for (pattern, expected) in [
            (CoveragePattern::Wildcard, "_"),
            (con("Zero", vec![]), "Zero"),
            (con("Succ", vec![CoveragePattern::Wildcard]), "Succ(_)"),
            (
                con("Succ", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                "Succ(Succ(_))",
            ),
            (
                con("Pair", vec![con("Zero", vec![]), CoveragePattern::Wildcard]),
                "Pair(Zero, _)",
            ),
        ] {
            assert_eq!(pattern.print_to_string(None), expected);
        }
    }

    #[test]
    fn coverage_observation_prints_names_and_ordered_pattern_arguments() {
        for (observation, expected) in [
            (obs("head", vec![]), "head"),
            (obs("apply", vec![CoveragePattern::Wildcard]), "apply(_)"),
            (
                obs("apply", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                "apply(Succ(_))",
            ),
            (
                obs("send", vec![con("Zero", vec![]), CoveragePattern::Wildcard]),
                "send(Zero, _)",
            ),
        ] {
            assert_eq!(observation.print_to_string(None), expected);
        }
    }

    #[test]
    fn coverage_witness_prints_the_unconstrained_case_as_a_wildcard() {
        let witness = CoverageWitness {
            patterns: vec![],
            tail: vec![],
        };

        assert_eq!(witness.print_to_string(None), "_");
    }

    #[test]
    fn coverage_witness_prints_one_pattern_without_outer_parentheses() {
        for (pattern, expected) in [
            (CoveragePattern::Wildcard, "_"),
            (con("Zero", vec![]), "Zero"),
            (con("Succ", vec![CoveragePattern::Wildcard]), "Succ(_)"),
        ] {
            let witness = CoverageWitness {
                patterns: vec![pattern],
                tail: vec![],
            };
            assert_eq!(witness.print_to_string(None), expected);
        }
    }

    #[test]
    fn coverage_witness_prints_multiple_patterns_as_an_ordered_tuple() {
        let witness = CoverageWitness {
            patterns: vec![
                con("Zero", vec![]),
                CoveragePattern::Wildcard,
                con("Succ", vec![CoveragePattern::Wildcard]),
            ],
            tail: vec![],
        };

        assert_eq!(witness.print_to_string(None), "(Zero, _, Succ(_))");
    }

    #[test]
    fn coverage_witness_prints_a_single_observation_without_extra_punctuation() {
        for (observation, expected) in [
            (obs("head", vec![]), "head"),
            (obs("apply", vec![con("Zero", vec![])]), "apply(Zero)"),
        ] {
            let witness = CoverageWitness {
                patterns: vec![],
                tail: vec![observation],
            };
            assert_eq!(witness.print_to_string(None), expected);
        }
    }

    #[test]
    fn coverage_witness_joins_observations_with_dots_in_call_order() {
        let witness = CoverageWitness {
            patterns: vec![],
            tail: vec![
                obs("apply", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                obs("tail", vec![]),
                obs("head", vec![]),
            ],
        };

        assert_eq!(witness.print_to_string(None), "apply(Succ(_)).tail.head");
    }

    #[test]
    fn coverage_witness_separates_a_pattern_and_a_path_with_a_semicolon() {
        let witness = CoverageWitness {
            patterns: vec![con("Zero", vec![])],
            tail: vec![obs("head", vec![])],
        };

        assert_eq!(witness.print_to_string(None), "(Zero ; head)");
    }

    #[test]
    fn coverage_witness_prints_mixed_components_without_changing_them() {
        let witness = CoverageWitness {
            patterns: vec![con("Zero", vec![]), CoveragePattern::Wildcard],
            tail: vec![
                obs("apply", vec![CoveragePattern::Wildcard]),
                obs("head", vec![]),
            ],
        };
        let original = witness.clone();

        assert_eq!(witness.print_to_string(None), "(Zero, _ ; apply(_).head)");
        assert_eq!(witness, original);
    }

    #[test]
    fn coverage_witness_prints_a_reconstructed_nested_constructor_gap() {
        let matrix = vec![
            usefulness_row(vec![con("Zero", vec![])], vec![]),
            usefulness_row(vec![con("Succ", vec![con("Zero", vec![])])], vec![]),
        ];
        let witness = missing(
            &matrix,
            &vec![prd_subject(nat())],
            &CoverageReturn::Done,
            &search_environment(),
        )
        .unwrap()
        .expect("The nested Succ case must be uncovered");

        assert_eq!(witness.print_to_string(None), "Succ(Succ(_))");
    }

    #[test]
    fn coverage_witness_prints_a_reconstructed_generic_observation_gap() {
        let matrix = vec![
            usefulness_row(
                vec![],
                vec![obs("apply", vec![con("Zero", vec![])]), obs("head", vec![])],
            ),
            usefulness_row(
                vec![],
                vec![
                    obs("apply", vec![con("Succ", vec![CoveragePattern::Wildcard])]),
                    obs("head", vec![]),
                ],
            ),
        ];
        let witness = missing(
            &matrix,
            &vec![],
            &CoverageReturn::Codata(function_ty()),
            &search_environment(),
        )
        .unwrap()
        .expect("The stream tail must be uncovered");

        assert_eq!(witness.print_to_string(None), "apply(Zero).tail");
    }

    #[test]
    fn coverage_witness_text_is_embedded_in_the_non_exhaustive_match_error() {
        let witness = CoverageWitness {
            patterns: vec![],
            tail: vec![obs("apply", vec![con("Zero", vec![])]), obs("head", vec![])],
        };
        let error = Error::NonExhaustiveMatch {
            span: dummy_span(),
            witness: witness.print_to_string(None),
        };

        assert_eq!(
            error.to_string(),
            "Non-exhaustive match. Missing case: apply(Zero).head"
        );
    }
}

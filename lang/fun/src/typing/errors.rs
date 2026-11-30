// FIXME: Ignore false positive lints resulting from a bug in Rust 1.92
// https://github.com/rust-lang/rust/issues/147648
#![allow(unused_assignments)]

//! This module defines the errors that cann occur during typechecking.

use derivative::Derivative;
use miette::{Diagnostic, SourceSpan};
use thiserror::Error;

use crate::syntax::declarations::Polarity;
use crate::syntax::names::{Covar, Name, Var};

/// This enum defines the errors that can occur during typechecking.
#[derive(Derivative, Error, Diagnostic, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub enum Error {
    /// Name was defined multiple times
    #[error("{name} was defined multiple times.")]
    #[diagnostic(code("T-001"))]
    DefinedMultipleTimes {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// The name that was defined multiple times
        name: Name,
    },
    /// Name was not defined
    #[error("{name} is undefined.")]
    #[diagnostic(code("T-002"))]
    Undefined {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// The undefined name
        name: Name,
    },
    /// Unexpected term or type
    #[error("Expected: {expected}\nGot: {got}")]
    #[diagnostic(code("T-003"))]
    Mismatch {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// What was expected
        expected: String,
        /// What was found
        got: String,
    },
    /// Variable was not bound before use
    #[error("Unbound variable: {var}")]
    #[diagnostic(code("T-004"))]
    UnboundVariable {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// The unbound variable
        var: Var,
    },
    /// Covariable was not bound before use
    #[error("Unbound covariable: {covar}")]
    #[diagnostic(code("T-005"))]
    UnboundCovariable {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// The unbound covariable
        covar: Covar,
    },
    /// Argument arity mismatch
    #[error("Wrong number of arguments.\nExpected: {expected}\nGot: {got}")]
    #[diagnostic(code("T-006"))]
    WrongNumberOfArguments {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// The expected number of arguments
        expected: usize,
        /// The actual number of arguments
        got: usize,
    },
    /// Found a covariable where a term was expected
    #[error("Expected a term argument but found a covariable.")]
    #[diagnostic(code("T-007"))]
    ExpectedTermGotCovariable {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
    },
    /// Found a term where a covariable was expected
    #[error("Expected a covariable argument but found a term.")]
    #[diagnostic(code("T-008"))]
    ExpectedCovariableGotTerm {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
    },
    /// Found a pattern match with no patterns
    #[error("Empty matches are not supported.")]
    #[diagnostic(code("T-009"))]
    EmptyMatch {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
    },
    /// A missing destructor pattern in a copattern match
    #[error("Missing destructors in new expression: {dtor}")]
    #[diagnostic(code("T-010"))]
    MissingDtorInNew {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// The destructor name
        dtor: String,
    },
    /// Expected i64, but got a different type
    #[error("Expected type i64 for new expression.")]
    #[diagnostic(code("T-011"))]
    ExpectedI64ForNew {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
    },
    /// Expected data type but found a different type
    #[error("Expected data type {data} for new expression.")]
    #[diagnostic(code("T-012"))]
    ExpectedDataForNew {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// The data type that was expected
        data: Name,
    },
    /// Arity mismatch in pattern or copattern
    #[error("Wrong number of binders in clause.\nExpected: {expected}\nProvided: {provided}")]
    #[diagnostic(code("T-013"))]
    WrongNumberOfBinders {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// The expected number of arguments
        expected: usize,
        /// The found number of arguments
        provided: usize,
    },
    /// Unexpected chirality or type in context
    #[error("Mismatch in typing context.\nExpected: {expected}\nProvided: {provided}")]
    #[diagnostic(code("T-014"))]
    TypingContextMismatch {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// What was expected
        expected: String,
        /// What was provided
        provided: String,
    },
    /// Missing pattern in pattern match
    #[error("Missing constructor pattern in case expression: {ctor}")]
    #[diagnostic(code("T-015"))]
    MissingCtorInCase {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// The missing constructor name
        ctor: String,
    },
    /// Extra patterns in pattern match
    #[error("Unexpected constructors in case expression: {ctors}")]
    #[diagnostic(code("T-016"))]
    UnexpectedCtorsInCase {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// The extra constructor name(s)
        ctors: String,
    },
    /// Extra copatterns in copattern match
    #[error("Unexpected destructors in new expression: {dtors}")]
    #[diagnostic(code("T-017"))]
    UnexpectedDtorsInNew {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// The extra destructor name(s)
        dtors: String,
    },
    /// The same variable was bound more than once
    #[error("{var} is bound multiple times in parameter list of {name}.")]
    #[diagnostic(code("T-018"))]
    VarBoundMultipleTimes {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// The variable that was bound multiple times
        var: Var,
        /// The definition in which the variable was used
        name: Name,
    },
    /// The same covariable was bound more than once
    #[error("{covar} is bound multiple times in parameter list {name}.")]
    #[diagnostic(code("T-019"))]
    CovarBoundMultipleTimes {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// The covariable that was bound multiple times
        covar: Covar,
        /// The definition in which the covariable was used
        name: Name,
    },
    /// The same type parameter was bound more than once
    #[error("{param} is bound multiple times in type parameter list of {name}.")]
    #[diagnostic(code("T-020"))]
    TypeParameterBoundMultipleTimes {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// The type parameter that was bound multiple times
        param: Name,
        /// The definition in which the type parameter was used
        name: Name,
    },
    /// Expected i64 as type of constructor
    #[error("Expected type i64 for constructor.")]
    #[diagnostic(code("T-021"))]
    ExpectedI64ForConstructor {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: SourceSpan,
        /// The constructor name
        name: Name,
    },
    /// Type argument arity mismatch
    #[error("Wrong number of type arguments.\nExpected: {expected}\nGot: {got}")]
    #[diagnostic(code("T-022"))]
    WrongNumberOfTypeArguments {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// The expected number of arguments
        expected: usize,
        /// The actual number of arguments
        got: usize,
    },
    /// Use of undefined name or type arguments
    #[error("{name} is undefined.\nPerhaps the annotated type arguments are wrong: {type_args}")]
    #[diagnostic(code("T-023"))]
    UndefinedWrongTypeArguments {
        /// The source location
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// The undefined name
        name: Name,
        /// The provided type arguments
        type_args: String,
    },
    /// A type argument's polarity does not match the declared polarity of the corresponding type
    /// parameter (`data`/`+` = positive, `codata`/`-` = negative)
    #[error("Polarity mismatch for type parameter `{param}`.\nExpected: {expected}\nGot: {got}")]
    #[diagnostic(code("T-024"))]
    PolarityMismatch {
        /// The source location
        #[label]
        span: Option<SourceSpan>,
        /// The type parameter whose declared polarity was violated
        param: Name,
        /// The declared polarity of the parameter
        expected: Polarity,
        /// The actual polarity of the supplied type argument
        got: Polarity,
    },
    /// Two types that must be equal cannot be unified
    #[error("Cannot unify the types {lhs} and {rhs}")]
    #[diagnostic(code("T-025"))]
    ConflictingTypes {
        /// source location of one of the types
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// left type
        lhs: Name,
        /// right type
        rhs: Name,
    },
    /// Too few type constraints to infer a type
    #[error("Cannot infer the type of this term: too few constraints. A type annotation may help.")]
    #[diagnostic(code("T-026"))]
    CannotInferType {
        /// source location of the term whose type cannot be inferred
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
    },
    /// The overload resolution failed, because several worlds are possible
    #[error(
        "Type inference failed because the overloading is ambiguous. There are {number_worlds} possible overload resolutions."
    )]
    #[diagnostic(code("T-027"))]
    AmbiguousOverloadResolution {
        /// number of possible worlds
        number_worlds: u32,
    },
    /// The overload resolution failed, because no world is possible
    #[error("Type inference failed because there is no valid overload resolution.")]
    #[diagnostic(code("T-028"))]
    NoOverloadResolution {},
    /// An overloaded function was defined twice with the same signature
    #[error(
        "The function {name} was defined multiple times with the same signature. Overloaded functions need distinct signatures."
    )]
    #[diagnostic(code("T-029"))]
    DuplicateOverloadSignature {
        /// source location of the second definition
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// The name of the definition
        name: String,
    },
    /// A type would have to contain itself
    #[error(
        "Cannot infer the type: it would be infinite, since it must equal {ty}, which contains it."
    )]
    #[diagnostic(code("T-030"))]
    InfiniteType {
        /// source location of the type
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// the type containing itself
        ty: String,
    },
    /// A type parameter bound by a clause is used outside of the clause
    #[error("The type parameter {name} is used outside of the clause that binds it.")]
    #[diagnostic(code("T-031"))]
    EscapingTypeParameter {
        /// source location of the term whose type contains the type parameter
        #[label]
        #[derivative(PartialEq = "ignore")]
        span: Option<SourceSpan>,
        /// the type parameter
        name: Name,
    },
}

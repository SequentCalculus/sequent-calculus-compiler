//! Integration tests from checked Fun through flattening to flat Core typing.

use core_lang::{
    pattern_flattening::traverse::flatten_program,
    syntax::{Arguments, Chi, Prog, Statement, Term, arguments::Argument},
    typing::check_program,
};
use fun::parser::parse_module;
use fun2core::program::compile_prog;

const DECLARATIONS: &str = r#"
data Nat { Zero, Succ(pred: Nat) }
data Pair { Pair(left: Nat, right: Nat) }
codata Stream { head: Nat, tail: Stream }
codata Fun { apply(n: Nat): Stream }
"#;

fn nested_in_arguments(args: &Arguments) -> usize {
    args.entries
        .iter()
        .map(|arg| match arg {
            Argument::Producer(p) => nested_in_term(p),
            Argument::Consumer(c) => nested_in_term(c),
        })
        .sum()
}

fn nested_in_term<C: Chi>(term: &Term<C>) -> usize {
    match term {
        Term::XVar(_) | Term::Literal(_) => 0,
        Term::Op(op) => nested_in_term(op.fst.as_ref()) + nested_in_term(op.snd.as_ref()),
        Term::Mu(mu) => nested_in_statement(mu.statement.as_ref()),
        Term::Xtor(xtor) => nested_in_arguments(&xtor.args),
        Term::XCase(xcase) => xcase
            .clauses
            .iter()
            .map(|clause| nested_in_statement(clause.body.as_ref()))
            .sum(),
        Term::NestedXCase(xcase) => {
            1 + xcase
                .clauses
                .iter()
                .map(|clause| nested_in_statement(clause.body.as_ref()))
                .sum::<usize>()
        }
    }
}

fn nested_in_statement(statement: &Statement) -> usize {
    match statement {
        Statement::Cut(cut) => {
            nested_in_term(cut.producer.as_ref()) + nested_in_term(cut.consumer.as_ref())
        }
        Statement::IfC(ifc) => {
            nested_in_term(ifc.fst.as_ref())
                + ifc.snd.as_deref().map_or(0, nested_in_term)
                + nested_in_statement(ifc.thenc.as_ref())
                + nested_in_statement(ifc.elsec.as_ref())
        }
        Statement::PrintI64(print) => {
            nested_in_term(print.arg.as_ref()) + nested_in_statement(print.next.as_ref())
        }
        Statement::Call(call) => nested_in_arguments(&call.args),
        Statement::Exit(exit) => nested_in_term(exit.arg.as_ref()),
    }
}

fn nested_in_program(program: &Prog) -> usize {
    program
        .defs
        .iter()
        .map(|def| nested_in_statement(&def.body))
        .sum()
}

/// Runs the production stages and returns flat Core plus the original definition count.
fn through_pipeline(definitions: &str) -> (Prog, usize) {
    let source = format!("{DECLARATIONS}\n{definitions}");
    let checked = parse_module(&source)
        .expect("The integration program must parse")
        .check()
        .expect("The integration program must typecheck in Fun");

    let mut compiled = compile_prog(checked);

    assert!(
        nested_in_program(&compiled) > 0,
        "The test must exercise NestedXCase translation"
    );

    let original_definitions = compiled.defs.len();

    compiled.uniquify();
    let flattened = flatten_program(compiled).expect("Nested Core must flatten successfully");

    // Inspect every definition, including generated failure handlers.
    assert_eq!(
        nested_in_program(&flattened),
        0,
        "Flattening must remove all NestedXCase nodes"
    );

    check_program(&flattened).expect("The flattened program must pass flat Core typing");

    (flattened, original_definitions)
}

#[test]
fn nested_constructor_case_reaches_well_typed_flat_core() {
    through_pipeline(
        r#"
        def inspect(n: Nat): Nat {
            n.case {
                Zero => Zero,
                Succ(Zero) => Zero,
                Succ(Succ(x)) => x
            }
        }
    "#,
    );
}

#[test]
fn variable_only_case_reaches_well_typed_flat_core() {
    through_pipeline(
        r#"
        def identity(n: Nat): Nat {
            n.case { whole => whole }
        }
    "#,
    );
}

#[test]
fn wildcard_only_case_preserves_access_to_outer_bindings() {
    through_pipeline(
        r#"
        def discard(n: Nat, fallback: Nat): Nat {
            n.case { _ => fallback }
        }
    "#,
    );
}

#[test]
fn irrefutable_vector_column_can_precede_nested_constructor_patterns() {
    through_pipeline(
        r#"
        def inspect_pair(p: Pair): Nat {
            p.case {
                Pair(x, Succ(y)) => x,
                Pair(_, Zero) => Zero
            }
        }
    "#,
    );
}

#[test]
fn mixed_case_generates_typed_handlers_without_definition_name_collisions() {
    let (flattened, original_definitions) = through_pipeline(
        r#"
        def match_fail_0(n: Nat): Nat { n }

        def choose(n: Nat, fallback: Nat): Nat {
            n.case {
                Succ(Zero) => fallback,
                _ => n
            }
        }
    "#,
    );

    assert!(
        flattened.defs.len() > original_definitions,
        "The mixed matrix must generate a failure-handler definition"
    );

    assert_eq!(
        flattened
            .defs
            .iter()
            .filter(|def| def.name.name == "match_fail_0")
            .count(),
        1
    );
}

#[test]
fn nested_comatches_inside_case_bodies_are_flattened() {
    through_pipeline(
        r#"
        def build(n: Nat): Stream {
            n.case {
                Zero => new { head => Zero, tail => build(n) },
                Succ(x) => new { head => x, tail => build(x) }
            }
        }
    "#,
    );
}

#[test]
fn sequential_observations_reach_well_typed_flat_core() {
    through_pipeline(
        r#"
        def observe(n: Nat, rest: Stream): Stream {
            new {
                head => n,
                tail.head => n,
                tail.tail => rest
            }
        }
    "#,
    );
}

#[test]
fn short_and_long_copattern_clauses_reach_well_typed_flat_core() {
    through_pipeline(
        r#"
        def select(n: Nat, rest: Stream): Fun {
            new {
                apply(Zero).head => n,
                apply(Succ(x)).head => x,
                apply(x) => rest
            }
        }
    "#,
    );
}

#[test]
fn outer_wildcard_only_comatch_reaches_well_typed_flat_core() {
    through_pipeline(
        r#"
        def wrap(n: Nat, rest: Stream, fallback: Fun): Fun {
            new { _ => fallback }
        }
    "#,
    );
}

#[test]
fn outer_wildcard_can_follow_a_nested_observation_path() {
    through_pipeline(
        r#"
        def select(n: Nat, rest: Stream, fallback: Fun): Fun {
            new {
                apply(Zero).head => n,
                _ => fallback
            }
        }
    "#,
    );
}

#[test]
fn outer_wildcard_can_precede_an_observation_path_during_translation() {
    // Redundancy warnings are a separate source-level analysis.
    through_pipeline(
        r#"
        def select(n: Nat, rest: Stream, fallback: Fun): Fun {
            new {
                _ => fallback,
                apply(Zero).head => n
            }
        }
    "#,
    );
}

#[test]
fn main_with_a_case_in_a_condition_reaches_well_typed_flat_core() {
    through_pipeline(
        r#"
        def main(): i64 {
            if ((Succ(Zero)).case { Zero => 0, Succ(x) => 1 }) == 1 {
                10
            } else {
                20
            }
        }
    "#,
    );
}

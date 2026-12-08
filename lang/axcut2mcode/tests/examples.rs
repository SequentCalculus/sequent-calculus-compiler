//! These tests translate the examples of [`axcut_examples`] into mcode and compare the result with
//! the goldenfiles in `tests/mcode`. The goldenfiles are updated with `UPDATE_GOLDENFILES=1`.

use axcut2mcode::translate_program;
use goldenfile::Mint;
use printer::Print;

use std::io::Write;

/// This function translates a program, checks that the result is well-formed, and compares it
/// with its goldenfile.
/// - `name` is the name of the goldenfile without the extension.
/// - `program` is the linearized AxCut program.
fn check_golden(name: &str, program: axcut::syntax::Prog) {
    let program = translate_program(&program);
    assert_eq!(program.check(), Ok(()));

    let mut mint = Mint::new("tests/mcode");
    let mut file = mint.new_goldenfile(format!("{name}.mcode")).unwrap();
    file.write_all(program.print_to_string(None).as_bytes())
        .unwrap();
}

#[test]
fn arith_exit() {
    check_golden("arith_exit", axcut_examples::arith_exit());
}

#[test]
fn arith_print() {
    check_golden("arith_print", axcut_examples::arith_print());
}

#[test]
fn closure_exit() {
    check_golden("closure_exit", axcut_examples::closure_exit());
}

#[test]
fn closure_print() {
    check_golden("closure_print", axcut_examples::closure_print());
}

#[test]
fn either_exit() {
    check_golden("either_exit", axcut_examples::either_exit());
}

#[test]
fn either_print() {
    check_golden("either_print", axcut_examples::either_print());
}

#[test]
fn list_exit() {
    check_golden("list_exit", axcut_examples::list_exit());
}

#[test]
fn list_print() {
    check_golden("list_print", axcut_examples::list_print());
}

#[test]
fn midi_exit() {
    check_golden("midi_exit", axcut_examples::midi_exit());
}

#[test]
fn midi_print() {
    check_golden("midi_print", axcut_examples::midi_print());
}

#[test]
fn mini_exit() {
    check_golden("mini_exit", axcut_examples::mini_exit());
}

#[test]
fn mini_print() {
    check_golden("mini_print", axcut_examples::mini_print());
}

#[test]
fn non_linear_exit() {
    check_golden("non_linear_exit", axcut_examples::non_linear_exit());
}

#[test]
fn non_linear_print() {
    check_golden("non_linear_print", axcut_examples::non_linear_print());
}

#[test]
fn quad_exit() {
    check_golden("quad_exit", axcut_examples::quad_exit());
}

#[test]
fn quad_print() {
    check_golden("quad_print", axcut_examples::quad_print());
}

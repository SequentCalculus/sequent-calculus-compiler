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
fn mini_exit() {
    check_golden("mini_exit", axcut_examples::mini_exit());
}

#[test]
fn mini_print() {
    check_golden("mini_print", axcut_examples::mini_print());
}

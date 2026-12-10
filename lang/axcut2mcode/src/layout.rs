//! This module contains the memory layout of the values of data and codata types. It is the only
//! place which knows this layout, so another layout or reference counting only changes this
//! module.
//!
//! A value of a data or codata type is a
//! reference to a block. Word 0 of the block holds the tag of the xtor for data types and the
//! method table for codata types. The remaining words hold the fields, one word per field, so field
//! `j` (counted from 0) is at index `j + 1`. A field holds either an integer or a reference to
//! another block.

use mcode::syntax::{Expression, Statement, Value, Variable};

/// The index of the word holding the tag or the method table
const WORD0: u64 = 0;

/// This function returns the number of words of a block.
/// - `fields` is the number of fields of the block.
fn block_size(fields: usize) -> u64 {
    fields as u64 + 1
}

/// This function returns the index of a field in a block.
/// - `field` is the position of the field, counted from 0.
fn field_index(field: usize) -> u64 {
    field as u64 + 1
}

/// This function allocates a block, writes the tag or the method table and the fields into it,
/// and continues with the given statement:
/// `target = new n+1; set target 0 word0; set target 1 x1; ...; set target n xn; next`.
/// - `target` is the variable bound to the block.
/// - `word0` is the tag or the method table.
/// - `fields` are the variables holding the values of the fields.
/// - `next` is the statement executed afterwards.
///
/// # Panics
///
/// A panic is caused if the target is one of the fields, because the block would overwrite the
/// value of the field before it is written into the block.
pub fn build_block(
    target: Variable,
    word0: Expression,
    fields: Vec<Variable>,
    next: Statement,
) -> Statement {
    assert!(
        !fields.contains(&target),
        "{target:?} is bound to a block while it is a field of the block"
    );
    let size: Expression = Value::Word(block_size(fields.len())).into();
    let words = std::iter::once((WORD0, word0)).chain(
        fields
            .into_iter()
            .enumerate()
            .map(|(field, value)| (field_index(field), Expression::from(value))),
    );
    // the statements are nested, so they are built from the last one backwards
    let next = words
        .rev()
        .fold(next, |next, (index, value)| Statement::Set {
            reference: target.clone().into(),
            index: Value::Word(index).into(),
            value,
            next: Box::new(next),
        });
    Statement::New {
        target,
        size,
        next: Box::new(next),
    }
}

/// This function loads the fields of a block into variables and continues with the given
/// statement: `x1 = get source 1; ...; xn = get source n; next`.
/// - `source` is the variable holding the block.
/// - `targets` are the variables bound to the values of the fields.
/// - `next` is the statement executed afterwards.
///
/// # Panics
///
/// A panic is caused if the source is one of the targets, because the remaining fields would be
/// loaded from the overwritten variable.
pub fn load_fields(source: &Variable, targets: Vec<Variable>, next: Statement) -> Statement {
    assert!(
        !targets.contains(source),
        "{source:?} is bound to a field while the fields are loaded from it"
    );
    // the statements are nested, so they are built from the last one backwards
    targets
        .into_iter()
        .enumerate()
        .rev()
        .fold(next, |next, (field, target)| Statement::Get {
            target,
            reference: source.clone().into(),
            index: Value::Word(field_index(field)).into(),
            next: Box::new(next),
        })
}

/// This function loads the tag or the method table of a block into a variable and continues with
/// the given statement: `target = get source 0; next`.
/// - `target` is the variable bound to the tag or the method table.
/// - `source` is the variable holding the block.
/// - `next` is the statement executed afterwards.
pub fn load_word0(target: Variable, source: &Variable, next: Statement) -> Statement {
    Statement::Get {
        target,
        reference: source.clone().into(),
        index: Value::Word(WORD0).into(),
        next: Box::new(next),
    }
}

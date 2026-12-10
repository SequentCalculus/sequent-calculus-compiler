//! This module generates the names of the mcode program. An AxCut variable is held by the mcode
//! variable made of its name and its id, like `x_3`, which is unique, because the ids of the
//! variables of a program are unique. The auxiliary variables, which hold intermediate values like
//! the tag of a block, get fresh ids beyond those of the program, so they never have the name of
//! a variable of the program.
//!
//! Labels, functions, and constant blocks are derived from a hint, which is usually the name of an
//! AxCut identifier. The hint is used unchanged if it is still free and is otherwise extended by
//! the first free suffix `_2`, `_3`, and so on. They are unique in the whole program. Variables
//! never have the name of a label, function, or constant block, because a name in an expression is
//! resolved to a function or constant block first.

use axcut::syntax::names::fresh_identifier;
use axcut::syntax::{ID, Identifier};
use mcode::syntax::names::KEYWORDS;
use mcode::syntax::{ConstantName, FunctionName, Label, Variable};

use std::collections::HashSet;

/// This function returns the mcode variable holding an AxCut variable. Its name consists of the
/// sanitized name and the id of the variable, like `x_3`. The id follows the last `_` and the ids
/// of the variables of a program are unique, so different variables get different names, and no
/// name is a keyword.
/// - `var` is the AxCut variable.
///
/// # Panics
///
/// A panic is caused if the id of the variable is 0, which means that it is not unique.
pub fn variable(var: &Identifier) -> Variable {
    assert_ne!(var.id, 0, "variable {} has no unique id", var.name);
    Variable(format!("{}_{}", sanitize(&var.name), var.id))
}

/// This struct keeps track of the names given out so far.
#[derive(Debug, Clone)]
pub struct Names {
    /// The labels, functions, and constant blocks, as well as the keywords of mcode
    global: HashSet<String>,
    /// The variables of the program and the auxiliary variables given out so far
    variables: HashSet<String>,
    /// The highest id of a variable so far
    max_id: ID,
}

impl Names {
    /// This function creates a generator in which the keywords of mcode and the variables of the
    /// program are taken.
    /// - `variables` are the variables of the AxCut program.
    /// - `max_id` is the highest id of the AxCut program.
    pub fn new<'a>(variables: impl IntoIterator<Item = &'a Identifier>, max_id: ID) -> Names {
        let mut names = Names {
            global: KEYWORDS.iter().map(|keyword| keyword.to_string()).collect(),
            variables: HashSet::new(),
            max_id,
        };
        for var in variables {
            names.max_id = names.max_id.max(var.id);
            names.variables.insert(variable(var).0);
        }
        names
    }

    /// This function generates a fresh auxiliary variable. It gets an id beyond those of the
    /// program, like `t_27`, and the next one if the name is taken by a label, function, or
    /// constant block.
    /// - `hint` is the name the variable should preferably have.
    pub fn fresh_variable(&mut self, hint: &str) -> Variable {
        loop {
            let candidate = variable(&fresh_identifier(&mut self.max_id, hint));
            if !self.global.contains(&candidate.0) {
                self.variables.insert(candidate.0.clone());
                return candidate;
            }
        }
    }

    /// This function generates a fresh label.
    /// - `hint` is the name the label should preferably have.
    pub fn fresh_label(&mut self, hint: &str) -> Label {
        Label(self.fresh_global(hint))
    }

    /// This function generates a fresh function name.
    /// - `hint` is the name the function should preferably have.
    pub fn fresh_function(&mut self, hint: &str) -> FunctionName {
        FunctionName(self.fresh_global(hint))
    }

    /// This function generates a fresh name for a constant block.
    /// - `hint` is the name the constant block should preferably have.
    pub fn fresh_constant(&mut self, hint: &str) -> ConstantName {
        ConstantName(self.fresh_global(hint))
    }

    /// This function generates a fresh name for a label, function, or constant block, which also
    /// differs from all variables given out so far.
    /// - `hint` is the name that should preferably be used.
    fn fresh_global(&mut self, hint: &str) -> String {
        let name = first_free(hint, |candidate| {
            self.global.contains(candidate) || self.variables.contains(candidate)
        });
        self.global.insert(name.clone());
        name
    }
}

/// This function returns the sanitized hint if it is free and otherwise the first free name among
/// the hint extended by `_2`, `_3`, and so on.
/// - `hint` is the preferred name.
/// - `taken` decides whether a name is taken.
fn first_free(hint: &str, taken: impl Fn(&str) -> bool) -> String {
    let base = sanitize(hint);
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|suffix| format!("{base}_{suffix}"))
        .find(|candidate| !taken(candidate))
        .expect("there are infinitely many candidates")
}

/// This function turns a hint into a valid name of the form `[A-Za-z_][A-Za-z0-9_]*`. The names
/// generated by monomorphization and type splitting are rewritten like in the assembly backends,
/// so `map[i64, i64]` becomes `map_i64_i64` and `Box#1` becomes `Box__1`. Every other invalid
/// character becomes `_`.
/// - `hint` is the name to sanitize.
pub fn sanitize(hint: &str) -> String {
    let mut name: String = hint
        .replace('[', "_")
        .replace(", ", "_")
        .replace(']', "")
        .replace('#', "__")
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect();
    // a name must not be empty or start with a digit
    if name.is_empty() || name.starts_with(|character: char| character.is_ascii_digit()) {
        name.insert(0, '_');
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_names() {
        let x = Identifier {
            name: "x".to_string(),
            id: 1,
        };
        assert_eq!(variable(&x).0, "x_1");

        let mut names = Names::new([&x], 2);
        assert_eq!(names.fresh_label("map[i64, i64]").0, "map_i64_i64");
        assert_eq!(names.fresh_label("Box#1").0, "Box__1");
        assert_eq!(names.fresh_label("new").0, "new_2");
        assert_eq!(names.fresh_label("x_1").0, "x_1_2");
        assert_eq!(names.fresh_constant("t_3").0, "t_3");
        assert_eq!(names.fresh_variable("t").0, "t_4");
        assert_eq!(names.fresh_function("t_4").0, "t_4_2");
    }
}

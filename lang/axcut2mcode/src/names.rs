//! This module generates the names of the mcode program. Every name is derived from a hint, which
//! is usually the name of an AxCut identifier. The hint is used unchanged if it is still free and
//! is otherwise extended by the first free suffix `_2`, `_3`, and so on.
//!
//! Labels, functions, and constant blocks are unique in the whole program. Variables are only
//! unique within one top-level definition of AxCut, together with the labels extracted from it,
//! which reuse its variables. Jumps between top-level definitions pass all values via the
//! parameters, so variables can be reused across them. The same holds for the functions emitted
//! for the clauses of closures, which start with no variables but their parameters, so each of
//! them has its own scope. Variables never have the name of a label, function, or constant block,
//! because a name in an expression is resolved to a function or constant block first.

use mcode::syntax::names::KEYWORDS;
use mcode::syntax::{ConstantName, FunctionName, Label, Variable};

use std::collections::HashSet;

/// This struct holds the variables of an enclosing scope while the variables of a function are
/// generated, see [`Names::enter_function`].
#[derive(Debug)]
pub struct Scope {
    /// The variables of the enclosing scope
    variables: HashSet<String>,
}

/// This struct keeps track of the names given out so far.
#[derive(Debug, Clone)]
pub struct Names {
    /// The labels, functions, and constant blocks, as well as the keywords of mcode
    global: HashSet<String>,
    /// The variables of all top-level definitions so far
    all_variables: HashSet<String>,
    /// The variables of the current top-level definition
    local_variables: HashSet<String>,
}

impl Default for Names {
    fn default() -> Self {
        Self::new()
    }
}

impl Names {
    /// This function creates a generator in which only the keywords of mcode are taken.
    pub fn new() -> Names {
        Names {
            global: KEYWORDS.iter().map(|keyword| keyword.to_string()).collect(),
            all_variables: HashSet::new(),
            local_variables: HashSet::new(),
        }
    }

    /// This function starts a new top-level definition, in which the given variables are taken.
    /// - `parameters` are the parameters of the top-level definition.
    pub fn enter_definition(&mut self, parameters: &[Variable]) {
        self.local_variables = parameters
            .iter()
            .map(|parameter| parameter.0.clone())
            .collect();
    }

    /// This function starts the scope of a function emitted for a clause of a closure, in which
    /// no variable is taken yet, and returns the enclosing scope.
    pub fn enter_function(&mut self) -> Scope {
        Scope {
            variables: std::mem::take(&mut self.local_variables),
        }
    }

    /// This function returns to the enclosing scope after the scope of a function.
    /// - `outer` is the enclosing scope returned by [`Names::enter_function`].
    pub fn leave_function(&mut self, outer: Scope) {
        self.local_variables = outer.variables;
    }

    /// This function generates a fresh variable in the current scope.
    /// - `hint` is the name the variable should preferably have.
    pub fn fresh_variable(&mut self, hint: &str) -> Variable {
        let name = first_free(hint, |candidate| {
            self.global.contains(candidate) || self.local_variables.contains(candidate)
        });
        self.local_variables.insert(name.clone());
        self.all_variables.insert(name.clone());
        Variable(name)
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
            self.global.contains(candidate) || self.all_variables.contains(candidate)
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

    /// This test checks that names from monomorphization keep their numbers, that keywords and
    /// taken names get a suffix, that variables of different top-level definitions and of a
    /// function and its enclosing scope may share a name, and that labels never share a name with
    /// a variable.
    #[test]
    fn fresh_names() {
        let mut names = Names::new();
        assert_eq!(names.fresh_label("map[i64, i64]").0, "map_i64_i64");
        assert_eq!(names.fresh_label("Box#1").0, "Box__1");

        names.enter_definition(&[]);
        assert_eq!(names.fresh_variable("x").0, "x");
        assert_eq!(names.fresh_variable("x").0, "x_2");
        assert_eq!(names.fresh_variable("new").0, "new_2");

        names.enter_definition(&[]);
        assert_eq!(names.fresh_variable("x").0, "x");
        let outer = names.enter_function();
        assert_eq!(names.fresh_variable("x").0, "x");
        names.leave_function(outer);
        assert_eq!(names.fresh_variable("x").0, "x_2");
        assert_eq!(names.fresh_label("x").0, "x_3");
        assert_eq!(names.fresh_variable("x_3").0, "x_3_2");
    }
}

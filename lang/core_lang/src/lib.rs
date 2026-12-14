//! This crate contains the [syntax] for the Core intermediate representation, as well as some
//! infrastructure [traits] and moreover a trait for transforming a Core program into the
//! [focused](traits::focus::Focusing) fragment of Core, where only (co)variables are allowed in
//! argument positions.

pub mod pattern_flattening;
pub mod pattern_typing;
pub mod syntax;
pub mod traits;
pub mod typing;

#[cfg(test)]
pub mod test_common {
    use crate::syntax::*;
    extern crate self as core_lang;
    use core_macros::{covar, id, var};

    type IdentifierTermPrd = Vec<(Identifier, Term<Prd>)>;
    type IdentifierTermCns = Vec<(Identifier, Term<Cns>)>;

    pub fn example_subst() -> (IdentifierTermPrd, IdentifierTermCns) {
        let prod_subst = vec![(id!("x"), var!(id!("y")).into())];
        let cons_subst = vec![(id!("a"), covar!(id!("b")).into())];
        (prod_subst, cons_subst)
    }
}

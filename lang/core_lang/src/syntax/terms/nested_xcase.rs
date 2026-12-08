use std::collections::BTreeSet;
use std::rc::Rc;

use crate::traits::{Subst, TypedFreeVars};

use crate::syntax::{
    AnyPattern, Chi, Chirality, Cns, ContextBinding, Identifier, Prd, Statement, Term, Ty,
    TypingContext,
};

/// An ordered match clause with one outer pattern and a statement body.
///
/// The body is shared through `Rc`. Pattern binders scope over the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NestedClause {
    /// The single outer pattern of this clause.
    pub pattern: AnyPattern,
    /// The statement executed when this clause is selected.
    pub body: Rc<Statement>,
}

/// The syntax representation of a nested match or comatch.
///
/// `Cns` represents case^N and `Prd` represents new^N.
/// Outer clause patterns must have the opposite chirality to the terms.
/// This struct alone does not enforce that invariant or exhaustiveness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NestedXCase<C: Chi> {
    /// The chirality of the match term itself.
    pub prdcns: C,
    /// Clauses in source order, which must be preserved for first-match semantics.
    pub clauses: Vec<NestedClause>,
    /// The type consumed by case^N or produced by new^N.
    pub ty: Ty,
}

impl<C: Chi> crate::traits::Typed for NestedXCase<C> {
    fn get_type(&self) -> Ty {
        self.ty.clone()
    }
}

impl NestedClause {
    /// Returns the annotated pattern binders in traversal order.
    pub fn binder_context(&self) -> TypingContext {
        let mut bindings = vec![];
        self.pattern.collect_binders(&mut bindings);

        TypingContext { bindings }
    }
}

impl TypedFreeVars for NestedClause {
    fn typed_free_vars(&self, vars: &mut BTreeSet<ContextBinding>) {
        let mut vars_body = BTreeSet::new();
        self.body.typed_free_vars(&mut vars_body);
        let bindings = self.binder_context();

        for binding in &bindings.bindings {
            vars_body.remove(binding);
        }

        vars.extend(vars_body);
    }
}

impl<C: Chi> TypedFreeVars for NestedXCase<C> {
    fn typed_free_vars(&self, vars: &mut BTreeSet<ContextBinding>) {
        for clause in &self.clauses {
            clause.typed_free_vars(vars);
        }
    }
}

impl Subst for NestedClause {
    type Target = NestedClause;

    fn subst_sim(
        mut self,
        prod_subst: &[(Identifier, Term<Prd>)],
        cons_subst: &[(Identifier, Term<Cns>)],
    ) -> Self::Target {
        let pattern_binder = self.binder_context();

        let mut prod_subst_reduced: Vec<(Identifier, Term<Prd>)> = vec![];
        let mut cons_subst_reduced: Vec<(Identifier, Term<Cns>)> = vec![];

        for (name, replacement) in prod_subst {
            let mut is_bound = false;

            for binding in &pattern_binder.bindings {
                if binding.chi == Chirality::Prd && &binding.var == name {
                    is_bound = true;
                    break;
                }
            }

            if !is_bound {
                prod_subst_reduced.push((name.clone(), replacement.clone()));
            }
        }

        for (name, replacement) in cons_subst {
            let mut is_bound = false;

            for binding in &pattern_binder.bindings {
                if binding.chi == Chirality::Cns && &binding.var == name {
                    is_bound = true;
                    break;
                }
            }

            if !is_bound {
                cons_subst_reduced.push((name.clone(), replacement.clone()));
            }
        }

        self.body = self
            .body
            .subst_sim(&prod_subst_reduced, &cons_subst_reduced);

        self
    }
}

impl<C: Chi> Subst for NestedXCase<C> {
    type Target = NestedXCase<C>;

    fn subst_sim(
        mut self,
        prod_subst: &[(Identifier, Term<Prd>)],
        cons_subst: &[(Identifier, Term<Cns>)],
    ) -> Self::Target {
        self.clauses = self.clauses.subst_sim(prod_subst, cons_subst);

        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::{Cut, IfC, IfSort, Literal, Pattern, XVar, Xtor};

    fn id(name: &str) -> Identifier {
        Identifier::new(name.to_string())
    }

    fn nat() -> Ty {
        Ty::Decl(id("Nat"))
    }

    fn producer(name: &str) -> Term<Prd> {
        Term::XVar(XVar {
            prdcns: Prd,
            var: id(name),
            ty: nat(),
        })
    }

    fn consumer(name: &str) -> Term<Cns> {
        Term::XVar(XVar {
            prdcns: Cns,
            var: id(name),
            ty: nat(),
        })
    }

    fn producer_pattern(name: &str) -> AnyPattern {
        AnyPattern::Producer(Pattern::XVar(XVar {
            prdcns: Prd,
            var: id(name),
            ty: nat(),
        }))
    }

    fn consumer_pattern(name: &str) -> AnyPattern {
        AnyPattern::Consumer(Pattern::XVar(XVar {
            prdcns: Cns,
            var: id(name),
            ty: nat(),
        }))
    }

    fn wildcard() -> AnyPattern {
        AnyPattern::Producer(Pattern::Wildcard {
            chi: Prd,
            ty: nat(),
        })
    }

    fn nested_pattern() -> AnyPattern {
        AnyPattern::Producer(Pattern::Xtor(Xtor {
            prdcns: Prd,
            name: id("Send"),
            ty: Ty::Decl(id("Request")),
            args: vec![
                AnyPattern::Producer(Pattern::Xtor(Xtor {
                    prdcns: Prd,
                    name: id("Succ"),
                    ty: nat(),
                    args: vec![producer_pattern("x")],
                })),
                consumer_pattern("alpha"),
            ],
        }))
    }

    fn cut(p: &str, c: &str) -> Statement {
        Statement::Cut(Cut::new(producer(p), consumer(c), nat()))
    }

    // Both branches contribute to free-variable analysis and substitution.
    fn branches(left: Statement, right: Statement) -> Statement {
        Statement::IfC(IfC {
            sort: IfSort::Equal,
            fst: Rc::new(Term::Literal(Literal { lit: 0 })),
            snd: None,
            thenc: Rc::new(left),
            elsec: Rc::new(right),
        })
    }

    fn clause(pattern: AnyPattern, body: Statement) -> NestedClause {
        NestedClause {
            pattern,
            body: Rc::new(body),
        }
    }

    fn binding(name: &str, chi: Chirality) -> ContextBinding {
        ContextBinding {
            var: id(name),
            chi,
            ty: nat(),
        }
    }

    fn free_vars<T: TypedFreeVars>(value: &T) -> BTreeSet<ContextBinding> {
        let mut vars = BTreeSet::new();
        value.typed_free_vars(&mut vars);
        vars
    }

    #[test]
    fn free_variables_exclude_nested_binders_but_keep_outer_names() {
        let clause = clause(
            nested_pattern(),
            branches(cut("x", "alpha"), cut("z", "beta")),
        );

        assert_eq!(
            free_vars(&clause),
            BTreeSet::from([
                binding("z", Chirality::Prd),
                binding("beta", Chirality::Cns),
            ]),
        );
    }

    #[test]
    fn free_variables_respect_each_clause_scope_in_either_order() {
        let bound = clause(producer_pattern("x"), cut("x", "alpha"));
        let free = clause(wildcard(), cut("x", "beta"));

        for clauses in [vec![bound.clone(), free.clone()], vec![free, bound]] {
            let xcase = NestedXCase {
                prdcns: Cns,
                clauses,
                ty: nat(),
            };

            assert_eq!(
                free_vars(&xcase),
                BTreeSet::from([
                    binding("x", Chirality::Prd),
                    binding("alpha", Chirality::Cns),
                    binding("beta", Chirality::Cns),
                ]),
            );
        }
    }

    #[test]
    fn clause_binders_do_not_remove_previously_collected_free_variables() {
        let clause = clause(producer_pattern("x"), cut("x", "alpha"));

        let mut vars = BTreeSet::from([binding("x", Chirality::Prd)]);

        clause.typed_free_vars(&mut vars);

        assert_eq!(
            vars,
            BTreeSet::from([
                binding("x", Chirality::Prd),
                binding("alpha", Chirality::Cns),
            ]),
        );
    }

    #[test]
    fn substitution_protects_nested_binders_and_replaces_free_occurrences() {
        let original = clause(
            nested_pattern(),
            branches(cut("x", "alpha"), cut("z", "beta")),
        );

        let substituted = original.clone().subst_sim(
            &[
                (id("x"), producer("blocked_p")),
                (id("z"), producer("replacement_p")),
            ],
            &[
                (id("alpha"), consumer("blocked_c")),
                (id("beta"), consumer("replacement_c")),
            ],
        );

        assert_eq!(substituted.pattern, original.pattern);

        assert_eq!(
            substituted.body.as_ref(),
            &branches(cut("x", "alpha"), cut("replacement_p", "replacement_c"),),
        );

        assert_eq!(
            free_vars(&substituted),
            BTreeSet::from([
                binding("replacement_p", Chirality::Prd),
                binding("replacement_c", Chirality::Cns),
            ]),
        );
    }

    #[test]
    fn substitution_is_filtered_separately_for_each_clause() {
        let original = NestedXCase {
            prdcns: Cns,
            clauses: vec![
                clause(producer_pattern("x"), cut("x", "alpha")),
                clause(wildcard(), cut("x", "beta")),
            ],
            ty: nat(),
        };

        let substituted = original.clone().subst_sim(
            &[(id("x"), producer("y"))],
            &[(id("alpha"), consumer("a2")), (id("beta"), consumer("b2"))],
        );

        assert_eq!(
            substituted,
            NestedXCase {
                prdcns: Cns,
                clauses: vec![
                    clause(original.clauses[0].pattern.clone(), cut("x", "a2"),),
                    clause(original.clauses[1].pattern.clone(), cut("y", "b2"),),
                ],
                ty: nat(),
            },
        );
    }

    #[test]
    fn substitution_distinguishes_producer_and_consumer_binders() {
        let producer_bound = clause(producer_pattern("same"), cut("same", "same"));

        let consumer_bound = clause(consumer_pattern("same"), cut("same", "same"));

        let p_subst = [(id("same"), producer("new_p"))];
        let c_subst = [(id("same"), consumer("new_c"))];

        assert_eq!(
            producer_bound.subst_sim(&p_subst, &c_subst).body.as_ref(),
            &cut("same", "new_c"),
        );

        assert_eq!(
            consumer_bound.subst_sim(&p_subst, &c_subst).body.as_ref(),
            &cut("new_p", "same"),
        );
    }

    #[test]
    fn substitution_distinguishes_identifiers_with_the_same_spelling() {
        let mut bound_name = id("x");
        bound_name.id = 1;

        let mut free_name = id("x");
        free_name.id = 2;

        let pattern = AnyPattern::Producer(Pattern::XVar(XVar {
            prdcns: Prd,
            var: bound_name.clone(),
            ty: nat(),
        }));

        let body = Statement::Cut(Cut::new(
            Term::XVar(XVar {
                prdcns: Prd,
                var: free_name.clone(),
                ty: nat(),
            }),
            consumer("alpha"),
            nat(),
        ));

        let original = clause(pattern, body);

        let substituted = original.clone().subst_sim(
            &[
                (bound_name, producer("blocked")),
                (free_name, producer("replacement")),
            ],
            &[],
        );

        assert_eq!(substituted.pattern, original.pattern);
        assert_eq!(substituted.body.as_ref(), &cut("replacement", "alpha"),);
    }
}

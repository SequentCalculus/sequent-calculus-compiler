use std::collections::BTreeSet;
use std::rc::Rc;

use printer::tokens::{CASE, FAT_ARROW, NEW};
use printer::*;

use crate::traits::{Subst, TypedFreeVars, Uniquify};

use crate::syntax::{
    AnyPattern, Chi, Chirality, Cns, ContextBinding, ID, Identifier, Prd, Statement, Term, Ty,
    TypingContext, XVar,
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

impl Uniquify for NestedClause {
    fn uniquify(mut self, max_id: &mut ID) -> Self {
        let old_binders = self.binder_context();

        self.pattern = self.pattern.uniquify(max_id);
        let new_binders = self.binder_context();

        let mut prod_subst: Vec<(Identifier, Term<Prd>)> = vec![];
        let mut cons_subst: Vec<(Identifier, Term<Cns>)> = vec![];

        for (old, new) in old_binders.bindings.iter().zip(&new_binders.bindings) {
            if old.var != new.var {
                match old.chi {
                    Chirality::Prd => {
                        prod_subst.push((
                            old.var.clone(),
                            Term::XVar(XVar {
                                prdcns: Prd,
                                var: new.var.clone(),
                                ty: new.ty.clone(),
                            }),
                        ));
                    }
                    Chirality::Cns => {
                        cons_subst.push((
                            old.var.clone(),
                            Term::XVar(XVar {
                                prdcns: Cns,
                                var: new.var.clone(),
                                ty: new.ty.clone(),
                            }),
                        ));
                    }
                }
            }
        }

        self.body = self
            .body
            .subst_sim(&prod_subst, &cons_subst)
            .uniquify(max_id);

        self
    }
}

impl<C: Chi> Uniquify for NestedXCase<C> {
    fn uniquify(mut self, max_id: &mut ID) -> Self {
        self.clauses = self.clauses.uniquify(max_id);

        self
    }
}

impl Print for NestedClause {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        self.pattern
            .print(cfg, alloc)
            .append(alloc.space())
            .append(FAT_ARROW)
            .align()
            .append(alloc.line())
            .append(self.body.print(cfg, alloc).group())
            .nest(cfg.indent)
    }
}

impl<C: Chi> Print for NestedXCase<C> {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        let keyword = if self.prdcns.is_prd() {
            alloc.keyword(NEW)
        } else {
            alloc.keyword(CASE)
        };

        keyword
            .append(alloc.space())
            .append(super::clause::print_clauses(&self.clauses, cfg, alloc))
    }
}

impl<C: Chi> From<NestedXCase<C>> for Term<C> {
    fn from(value: NestedXCase<C>) -> Self {
        Term::NestedXCase(value)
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

    fn numbered_var<C: Chi>(chi: C, name: &str, number: ID) -> Term<C> {
        Term::XVar(XVar {
            prdcns: chi,
            var: Identifier {
                name: name.to_string(),
                id: number,
            },
            ty: nat(),
        })
    }

    fn numbered_binding(name: &str, chi: Chirality, number: ID) -> ContextBinding {
        let mut result = binding(name, chi);
        result.var.id = number;
        result
    }

    fn numbered_cut(p: &str, p_id: ID, c: &str, c_id: ID) -> Statement {
        Statement::Cut(Cut::new(
            numbered_var(Prd, p, p_id),
            numbered_var(Cns, c, c_id),
            nat(),
        ))
    }

    fn numbered_mu<C: Chi>(chi: C, name: &str, number: ID, body: Statement) -> Term<C> {
        Term::Mu(crate::syntax::Mu {
            prdcns: chi,
            variable: Identifier {
                name: name.to_string(),
                id: number,
            },
            statement: Rc::new(body),
            ty: nat(),
        })
    }

    #[test]
    fn uniquify_updates_nested_pattern_binders_and_body_occurrences_together() {
        let original = clause(nested_pattern(), cut("x", "alpha"));
        let mut max_id = 10;

        let renamed = original.clone().uniquify(&mut max_id);

        assert_eq!(max_id, 12);
        assert_eq!(
            renamed.binder_context().bindings,
            vec![
                numbered_binding("x", Chirality::Prd, 11),
                numbered_binding("alpha", Chirality::Cns, 12),
            ],
        );
        assert_eq!(renamed.body.as_ref(), &numbered_cut("x", 11, "alpha", 12),);
        assert_eq!(free_vars(&renamed), free_vars(&original));

        let AnyPattern::Producer(Pattern::Xtor(send)) = &renamed.pattern else {
            panic!("Expected a Send pattern");
        };

        assert_eq!(send.name, id("Send"));
        assert_eq!(send.ty, Ty::Decl(id("Request")));

        let AnyPattern::Producer(Pattern::Xtor(succ)) = &send.args[0] else {
            panic!("Expected a nested Succ pattern");
        };

        assert_eq!(succ.name, id("Succ"));
        assert_eq!(succ.ty, nat());
    }

    #[test]
    fn uniquify_recurses_through_nested_destructor_patterns() {
        let pattern = AnyPattern::Consumer(Pattern::Xtor(Xtor {
            prdcns: Cns,
            name: id("tail"),
            ty: Ty::Decl(id("Stream")),
            args: vec![AnyPattern::Consumer(Pattern::Xtor(Xtor {
                prdcns: Cns,
                name: id("head"),
                ty: Ty::Decl(id("Stream")),
                args: vec![consumer_pattern("alpha")],
            }))],
        }));

        let original = clause(pattern, cut("z", "alpha"));
        let mut max_id = 40;

        let renamed = original.clone().uniquify(&mut max_id);

        assert_eq!(max_id, 41);
        assert_eq!(
            renamed.binder_context().bindings,
            vec![numbered_binding("alpha", Chirality::Cns, 41)],
        );
        assert_eq!(renamed.body.as_ref(), &numbered_cut("z", 0, "alpha", 41),);
        assert_eq!(free_vars(&renamed), free_vars(&original));
    }

    #[test]
    fn uniquify_preserves_existing_binder_ids_and_free_identifiers() {
        let mut name = id("x");
        name.id = 7;

        let pattern = AnyPattern::Producer(Pattern::XVar(XVar {
            prdcns: Prd,
            var: name,
            ty: nat(),
        }));

        let original = clause(pattern, numbered_cut("x", 7, "alpha", 0));
        let mut max_id = 10;

        let renamed = original.clone().uniquify(&mut max_id);

        assert_eq!(renamed, original);
        assert_eq!(max_id, 10);
        assert_eq!(
            free_vars(&renamed),
            BTreeSet::from([binding("alpha", Chirality::Cns)]),
        );
    }

    #[test]
    fn uniquify_respects_mu_tilde_shadowing_and_is_idempotent() {
        let body = Statement::Cut(Cut::new(
            producer("x"),
            numbered_mu(Cns, "x", 0, cut("x", "alpha")),
            nat(),
        ));

        let original = clause(nested_pattern(), body);
        let mut max_id = 10;

        let renamed = original.clone().uniquify(&mut max_id);

        let expected_body = Statement::Cut(Cut::new(
            numbered_var(Prd, "x", 11),
            numbered_mu(Cns, "x", 13, numbered_cut("x", 13, "alpha", 12)),
            nat(),
        ));

        assert_eq!(max_id, 13);
        assert_eq!(
            renamed.binder_context().bindings,
            vec![
                numbered_binding("x", Chirality::Prd, 11),
                numbered_binding("alpha", Chirality::Cns, 12),
            ],
        );
        assert_eq!(renamed.body.as_ref(), &expected_body);
        assert_eq!(free_vars(&renamed), free_vars(&original));

        let repeated = renamed.clone().uniquify(&mut max_id);

        assert_eq!(repeated, renamed);
        assert_eq!(max_id, 13);
    }

    #[test]
    fn uniquify_respects_mu_shadowing_of_a_covariable() {
        let body = Statement::Cut(Cut::new(
            numbered_mu(Prd, "alpha", 0, cut("x", "alpha")),
            consumer("alpha"),
            nat(),
        ));

        let original = clause(nested_pattern(), body);
        let mut max_id = 10;

        let renamed = original.clone().uniquify(&mut max_id);

        let expected_body = Statement::Cut(Cut::new(
            numbered_mu(Prd, "alpha", 13, numbered_cut("x", 11, "alpha", 13)),
            numbered_var(Cns, "alpha", 12),
            nat(),
        ));

        assert_eq!(max_id, 13);
        assert_eq!(
            renamed.binder_context().bindings,
            vec![
                numbered_binding("x", Chirality::Prd, 11),
                numbered_binding("alpha", Chirality::Cns, 12),
            ],
        );
        assert_eq!(renamed.body.as_ref(), &expected_body);
        assert_eq!(free_vars(&renamed), free_vars(&original));
    }

    #[test]
    fn uniquify_visits_the_body_even_when_the_pattern_is_a_wildcard() {
        let body = Statement::Cut(Cut::new(
            numbered_mu(Prd, "alpha", 0, cut("z", "alpha")),
            consumer("outside"),
            nat(),
        ));

        let original = clause(wildcard(), body);
        let mut max_id = 50;

        let renamed = original.clone().uniquify(&mut max_id);

        let expected_body = Statement::Cut(Cut::new(
            numbered_mu(Prd, "alpha", 51, numbered_cut("z", 0, "alpha", 51)),
            consumer("outside"),
            nat(),
        ));

        assert_eq!(max_id, 51);
        assert_eq!(renamed.pattern, original.pattern);
        assert!(renamed.binder_context().bindings.is_empty());
        assert_eq!(renamed.body.as_ref(), &expected_body);
        assert_eq!(free_vars(&renamed), free_vars(&original));
    }

    #[test]
    fn uniquify_shares_the_counter_but_keeps_clause_scopes_separate() {
        let original = NestedXCase {
            prdcns: Cns,
            clauses: vec![
                clause(producer_pattern("x"), cut("x", "alpha")),
                clause(producer_pattern("x"), cut("x", "beta")),
            ],
            ty: nat(),
        };

        let mut max_id = 20;
        let renamed = original.clone().uniquify(&mut max_id);

        assert_eq!(max_id, 22);
        assert_eq!(renamed.prdcns, original.prdcns);
        assert_eq!(renamed.ty, original.ty);
        assert_eq!(renamed.clauses.len(), 2);

        assert_eq!(
            renamed.clauses[0].binder_context().bindings,
            vec![numbered_binding("x", Chirality::Prd, 21)],
        );
        assert_eq!(
            renamed.clauses[1].binder_context().bindings,
            vec![numbered_binding("x", Chirality::Prd, 22)],
        );
        assert_eq!(
            renamed.clauses[0].body.as_ref(),
            &numbered_cut("x", 21, "alpha", 0),
        );
        assert_eq!(
            renamed.clauses[1].body.as_ref(),
            &numbered_cut("x", 22, "beta", 0),
        );
        assert_eq!(free_vars(&renamed), free_vars(&original));
    }

    use crate::syntax::{
        Codata, CodataDeclaration, CtorSig, Data, DataDeclaration, Def, DtorSig, Prog,
    };
    use crate::traits::{Bind, Focusing, IsCovalue, IsValue, Typed};

    fn nested_case_term() -> Term<Cns> {
        NestedXCase {
            prdcns: Cns,
            ty: nat(),
            clauses: vec![
                clause(
                    AnyPattern::Producer(Pattern::Xtor(Xtor {
                        prdcns: Prd,
                        name: id("Succ"),
                        args: vec![producer_pattern("x")],
                        ty: nat(),
                    })),
                    cut("x", "alpha"),
                ),
                clause(
                    AnyPattern::Producer(Pattern::Xtor(Xtor {
                        prdcns: Prd,
                        name: id("Zero"),
                        args: vec![],
                        ty: nat(),
                    })),
                    cut("x", "alpha"),
                ),
            ],
        }
        .into()
    }

    fn nested_new_term() -> Term<Prd> {
        let stream = Ty::Decl(id("Stream"));

        NestedXCase {
            prdcns: Prd,
            ty: stream.clone(),
            clauses: vec![
                clause(
                    AnyPattern::Consumer(Pattern::Xtor(Xtor {
                        prdcns: Cns,
                        name: id("head"),
                        args: vec![consumer_pattern("alpha")],
                        ty: stream.clone(),
                    })),
                    cut("x", "alpha"),
                ),
                clause(
                    AnyPattern::Consumer(Pattern::Xtor(Xtor {
                        prdcns: Cns,
                        name: id("tail"),
                        args: vec![AnyPattern::Consumer(Pattern::XVar(XVar {
                            prdcns: Cns,
                            var: id("rest"),
                            ty: stream.clone(),
                        }))],
                        ty: stream,
                    })),
                    cut("x", "alpha"),
                ),
            ],
        }
        .into()
    }

    fn integration_program(context: TypingContext, body: Statement) -> Prog {
        Prog {
            defs: vec![Def {
                name: id("f"),
                context,
                body,
            }],
            data_types: vec![DataDeclaration {
                dat: Data,
                name: id("Nat"),
                xtors: vec![
                    CtorSig {
                        xtor: Data,
                        name: id("Zero"),
                        args: TypingContext::default(),
                    },
                    CtorSig {
                        xtor: Data,
                        name: id("Succ"),
                        args: TypingContext {
                            bindings: vec![binding("pred", Chirality::Prd)],
                        },
                    },
                ],
            }],
            codata_types: vec![CodataDeclaration {
                dat: Codata,
                name: id("Stream"),
                xtors: vec![
                    DtorSig {
                        xtor: Codata,
                        name: id("head"),
                        args: TypingContext {
                            bindings: vec![binding("result", Chirality::Cns)],
                        },
                    },
                    DtorSig {
                        xtor: Codata,
                        name: id("tail"),
                        args: TypingContext {
                            bindings: vec![ContextBinding {
                                var: id("next"),
                                chi: Chirality::Cns,
                                ty: Ty::Decl(id("Stream")),
                            }],
                        },
                    },
                ],
            }],
            max_id: 0,
        }
    }

    fn case_program() -> Prog {
        integration_program(
            TypingContext {
                bindings: vec![
                    binding("x", Chirality::Prd),
                    binding("alpha", Chirality::Cns),
                ],
            },
            Statement::Cut(Cut::new(producer("x"), nested_case_term(), nat())),
        )
    }

    fn new_program() -> Prog {
        let stream = Ty::Decl(id("Stream"));

        integration_program(
            TypingContext {
                bindings: vec![
                    binding("x", Chirality::Prd),
                    binding("alpha", Chirality::Cns),
                    ContextBinding {
                        var: id("k"),
                        chi: Chirality::Cns,
                        ty: stream.clone(),
                    },
                ],
            },
            Statement::Cut(Cut::new(
                nested_new_term(),
                Term::XVar(XVar {
                    prdcns: Cns,
                    var: id("k"),
                    ty: stream.clone(),
                }),
                stream,
            )),
        )
    }

    fn numbered_producer_pattern(name: &str, number: ID) -> AnyPattern {
        AnyPattern::Producer(Pattern::XVar(XVar {
            prdcns: Prd,
            var: Identifier {
                name: name.to_string(),
                id: number,
            },
            ty: nat(),
        }))
    }

    #[test]
    fn term_case_integrates_with_definition_uniquification_and_printing() {
        let mut program = case_program();
        let source = nested_case_term();

        assert_eq!(source.get_type(), nat());
        assert!(source.is_covalue(&program.codata_types));

        program.uniquify();

        assert_eq!(program.max_id, 3);
        assert_eq!(
            program.defs[0].context.bindings,
            vec![
                numbered_binding("x", Chirality::Prd, 1),
                numbered_binding("alpha", Chirality::Cns, 2),
            ],
        );

        let Statement::Cut(cut) = &program.defs[0].body else {
            panic!("Expected a cut")
        };

        assert_eq!(cut.producer.as_ref(), &numbered_var(Prd, "x", 1));

        let Term::NestedXCase(case) = cut.consumer.as_ref() else {
            panic!("Expected a nested case")
        };

        assert_eq!(
            case.clauses[0].binder_context().bindings,
            vec![numbered_binding("x", Chirality::Prd, 3)],
        );
        assert_eq!(
            case.clauses[0].body.as_ref(),
            &numbered_cut("x", 3, "alpha", 2),
        );
        assert_eq!(
            case.clauses[1].body.as_ref(),
            &numbered_cut("x", 1, "alpha", 2),
        );
        assert_eq!(
            free_vars(&program.defs[0].body),
            BTreeSet::from([
                numbered_binding("x", Chirality::Prd, 1),
                numbered_binding("alpha", Chirality::Cns, 2),
            ]),
        );

        assert!(program.print_to_string(None).contains("Succ(x_3)"));
    }

    #[test]
    fn term_new_integrates_with_definition_uniquification_and_printing() {
        let mut program = new_program();
        let source = nested_new_term();

        assert_eq!(source.get_type(), Ty::Decl(id("Stream")));
        assert!(source.is_value(&program.codata_types));

        program.uniquify();

        assert_eq!(program.max_id, 5);

        let Statement::Cut(cut) = &program.defs[0].body else {
            panic!("Expected a cut")
        };

        let Term::NestedXCase(new) = cut.producer.as_ref() else {
            panic!("Expected a nested new")
        };

        assert_eq!(
            new.clauses[0].binder_context().bindings,
            vec![numbered_binding("alpha", Chirality::Cns, 4)],
        );
        assert_eq!(
            new.clauses[0].body.as_ref(),
            &numbered_cut("x", 1, "alpha", 4),
        );
        assert_eq!(
            new.clauses[1].body.as_ref(),
            &numbered_cut("x", 1, "alpha", 2),
        );

        let expected_k = ContextBinding {
            var: Identifier {
                name: "k".to_string(),
                id: 3,
            },
            chi: Chirality::Cns,
            ty: Ty::Decl(id("Stream")),
        };

        assert_eq!(
            program.defs[0].context.bindings,
            vec![
                numbered_binding("x", Chirality::Prd, 1),
                numbered_binding("alpha", Chirality::Cns, 2),
                expected_k.clone(),
            ],
        );
        assert_eq!(
            free_vars(&program.defs[0].body),
            BTreeSet::from([
                numbered_binding("x", Chirality::Prd, 1),
                numbered_binding("alpha", Chirality::Cns, 2),
                expected_k,
            ]),
        );

        assert!(program.print_to_string(None).contains("head(alpha_4)"));
    }

    #[test]
    fn term_operations_recurse_into_nested_matches_in_clause_bodies() {
        let inner: Term<Cns> = NestedXCase {
            prdcns: Cns,
            ty: nat(),
            clauses: vec![
                clause(
                    AnyPattern::Producer(Pattern::Xtor(Xtor {
                        prdcns: Prd,
                        name: id("Succ"),
                        args: vec![producer_pattern("x")],
                        ty: nat(),
                    })),
                    cut("x", "alpha"),
                ),
                clause(wildcard(), cut("x", "beta")),
            ],
        }
        .into();

        let outer: Term<Cns> = NestedXCase {
            prdcns: Cns,
            ty: nat(),
            clauses: vec![clause(
                producer_pattern("x"),
                Statement::Cut(Cut::new(producer("x"), inner, nat())),
            )],
        }
        .into();

        assert_eq!(
            free_vars(&outer),
            BTreeSet::from([
                binding("alpha", Chirality::Cns),
                binding("beta", Chirality::Cns),
            ]),
        );

        let substituted = outer.subst_sim(
            &[(id("x"), producer("blocked_replacement"))],
            &[(id("alpha"), consumer("changed_alpha"))],
        );

        let mut max_id = 10;
        let renamed = substituted.uniquify(&mut max_id);

        let expected_inner: Term<Cns> = NestedXCase {
            prdcns: Cns,
            ty: nat(),
            clauses: vec![
                clause(
                    AnyPattern::Producer(Pattern::Xtor(Xtor {
                        prdcns: Prd,
                        name: id("Succ"),
                        args: vec![numbered_producer_pattern("x", 12)],
                        ty: nat(),
                    })),
                    numbered_cut("x", 12, "changed_alpha", 0),
                ),
                clause(wildcard(), numbered_cut("x", 11, "beta", 0)),
            ],
        }
        .into();

        let expected: Term<Cns> = NestedXCase {
            prdcns: Cns,
            ty: nat(),
            clauses: vec![clause(
                numbered_producer_pattern("x", 11),
                Statement::Cut(Cut::new(numbered_var(Prd, "x", 11), expected_inner, nat())),
            )],
        }
        .into();

        assert_eq!(max_id, 12);
        assert_eq!(renamed, expected);
        assert_eq!(
            free_vars(&renamed),
            BTreeSet::from([
                binding("changed_alpha", Chirality::Cns),
                binding("beta", Chirality::Cns),
            ]),
        );
    }

    #[test]
    fn term_phase_check_rejects_uncompiled_case_and_new() {
        for program in [case_program(), new_program()] {
            assert_eq!(
                crate::typing::check_program(&program),
                Err(crate::typing::TypingError::NestedMatchNotFlattened),
            );
        }
    }

    #[test]
    #[should_panic(expected = "Nested matches must be flattened before focusing")]
    fn term_focusing_rejects_a_nested_case() {
        let mut max_id = 0;
        let _ = nested_case_term().focus(&mut max_id);
    }

    #[test]
    #[should_panic(expected = "Nested matches must be flattened before focusing")]
    fn term_focusing_rejects_a_nested_new() {
        let mut max_id = 0;
        let _ = nested_new_term().focus(&mut max_id);
    }

    #[test]
    #[should_panic(expected = "Nested matches must be flattened before focusing")]
    fn term_binding_rejects_a_nested_case() {
        let mut max_id = 0;
        let _ = nested_case_term().bind(
            Box::new(|_, _| panic!("The continuation must not run")),
            &mut max_id,
        );
    }

    #[test]
    #[should_panic(expected = "Nested matches must be flattened before focusing")]
    fn term_binding_rejects_a_nested_new() {
        let mut max_id = 0;
        let _ = nested_new_term().bind(
            Box::new(|_, _| panic!("The continuation must not run")),
            &mut max_id,
        );
    }
}

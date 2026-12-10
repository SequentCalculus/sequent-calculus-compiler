//! Mutable bookkeeping for Core pattern compilation.

use super::matrix::atoms;

use std::collections::BTreeSet;

use crate::{
    pattern_compilation::failure::{FailureTarget, free_context},
    syntax::{
        Arguments, Call, Chirality, Cns, ContextBinding, Def, ID, Identifier, Prd, Prog, Statement,
        Term, TypingContext, XVar, fresh_identifier,
    },
    traits::{Subst, Typed},
};

/// Mutable bookkeeping shared by recursive calls of pattern compilation.
///
/// Tracks fresh local IDs, reserved definition names and generated
/// top-level failure handlers.
#[derive(Debug)]
pub struct CompilationState {
    /// Highest local identifier ID already allocated.
    pub max_id: ID,
    /// Next numeric suffix to try for a generated definition name.
    next_label: usize,
    /// Names reserved by existing or generated top-level definitions.
    used_def_names: BTreeSet<String>,
    /// Additional top-level definitions emitted by pattern compilation.
    pub generated_defs: Vec<Def>,
}

impl CompilationState {
    /// Initializes compilation bookkeeping from an existing Core program.
    pub fn new(program: &Prog) -> Self {
        let mut given_defs = BTreeSet::new();
        for def in &program.defs {
            given_defs.insert(def.name.name.clone());
        }

        Self {
            max_id: program.max_id,
            next_label: 0,
            used_def_names: given_defs,
            generated_defs: vec![],
        }
    }

    /// Allocates a fresh local identifier using the shared program ID counter.
    pub fn fresh_local(&mut self, base_name: &str) -> Identifier {
        fresh_identifier(&mut self.max_id, base_name)
    }

    /// Allocates and reserves an unused name for a generated failure handler.
    pub fn fresh_def_name(&mut self) -> Identifier {
        loop {
            let candidate = format!("match_fail_{}", self.next_label);
            self.next_label += 1;
            if self.used_def_names.insert(candidate.clone()) {
                return Identifier::new(candidate);
            }
        }
    }

    /// Copies a signature context with fresh local identifiers.
    ///
    /// Preserves field order, chiralities and types.
    pub fn fresh_context(&mut self, context: &TypingContext) -> TypingContext {
        let mut res_context = TypingContext::default();

        for binding in &context.bindings {
            let fresh_binding = ContextBinding {
                var: self.fresh_local(&binding.var.name),
                chi: binding.chi.clone(),
                ty: binding.ty.clone(),
            };
            res_context.bindings.push(fresh_binding);
        }

        res_context
    }

    /// Lifts a compiled fallback body into a fresh top-level definition.
    ///
    /// Its free atoms become call arguments - handler parameters receive fresh IDs.
    pub fn lift_failure(&mut self, body: Statement) -> FailureTarget {
        let free = free_context(&body);
        let parameters = self.fresh_context(&free);

        let mut prd_subst: Vec<(Identifier, Term<Prd>)> = vec![];
        let mut cns_subst: Vec<(Identifier, Term<Cns>)> = vec![];

        for (original, parameter) in free.bindings.iter().zip(&parameters.bindings) {
            match original.chi {
                Chirality::Prd => {
                    let xvar = Term::XVar(XVar {
                        prdcns: Prd,
                        var: parameter.var.clone(),
                        ty: parameter.ty.clone(),
                    });
                    prd_subst.push((original.var.clone(), xvar));
                }
                Chirality::Cns => {
                    let xvar = Term::XVar(XVar {
                        prdcns: Cns,
                        var: parameter.var.clone(),
                        ty: parameter.ty.clone(),
                    });
                    cns_subst.push((original.var.clone(), xvar));
                }
            }
        }

        let call_ty = body.get_type();
        let renamed_body = body.subst_sim(&prd_subst, &cns_subst);
        let handler_name = self.fresh_def_name();

        let handler_def = Def {
            name: handler_name.clone(),
            context: parameters,
            body: renamed_body,
        };

        self.generated_defs.push(handler_def);

        let original_subjects = atoms(&free);
        let mut args = Arguments::default();

        for subject in original_subjects {
            args.entries.push(subject.to_argument());
        }

        FailureTarget::Call(Call {
            name: handler_name,
            args,
            ty: call_ty,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::*;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    fn id(name: &str) -> Identifier {
        Identifier::new(name.to_string())
    }

    fn program(names: &[&str]) -> Prog {
        let mut defs: Vec<Def> = names
            .iter()
            .map(|name| Def {
                name: id(name),
                context: TypingContext::default(),
                body: Statement::Exit(Exit {
                    arg: Rc::new(Term::Literal(Literal { lit: 0 })),
                    ty: Ty::I64,
                }),
            })
            .collect();

        if let Some(first) = defs.first_mut() {
            first.context.bindings.push(ContextBinding {
                var: Identifier {
                    name: "existing".to_string(),
                    id: 40,
                },
                chi: Chirality::Prd,
                ty: Ty::I64,
            });
        }

        Prog {
            defs,
            data_types: vec![DataDeclaration {
                dat: Data,
                name: id("Nat"),
                xtors: vec![CtorSig {
                    xtor: Data,
                    name: id("Zero"),
                    args: TypingContext::default(),
                }],
            }],
            codata_types: vec![],
            max_id: 40,
        }
    }

    fn signature_context() -> TypingContext {
        TypingContext {
            bindings: vec![
                ContextBinding {
                    var: id("number"),
                    chi: Chirality::Prd,
                    ty: Ty::Decl(id("Nat")),
                },
                ContextBinding {
                    var: id("reply"),
                    chi: Chirality::Cns,
                    ty: Ty::I64,
                },
                ContextBinding {
                    var: id("count"),
                    chi: Chirality::Prd,
                    ty: Ty::I64,
                },
            ],
        }
    }

    #[test]
    fn local_allocation_continues_after_existing_program_ids() {
        let program = program(&["main"]);
        let mut state = CompilationState::new(&program);

        let first = state.fresh_local("x");
        let second = state.fresh_local("x");

        assert_eq!(
            first,
            Identifier {
                name: "x".to_string(),
                id: 41,
            }
        );
        assert_eq!(
            second,
            Identifier {
                name: "x".to_string(),
                id: 42,
            }
        );
        assert_eq!(state.max_id, 42);
        assert_eq!(program.max_id, 40);
        assert!(state.generated_defs.is_empty());
    }

    #[test]
    fn handler_names_skip_existing_names_and_are_not_reused() {
        let program = program(&["main", "match_fail_0", "match_fail_2"]);
        let snapshot = program.clone();
        let mut state = CompilationState::new(&program);

        let first = state.fresh_def_name();
        let second = state.fresh_def_name();
        let third = state.fresh_def_name();

        assert_eq!(first.name, "match_fail_1");
        assert_eq!(second.name, "match_fail_3");
        assert_eq!(third.name, "match_fail_4");
        assert_eq!(program, snapshot);
        assert!(state.generated_defs.is_empty());
    }

    #[test]
    fn fresh_context_preserves_field_order_types_and_chiralities() {
        let program = program(&["main"]);
        let mut state = CompilationState::new(&program);
        let original = signature_context();
        let snapshot = original.clone();

        let fresh = state.fresh_context(&original);

        assert_eq!(fresh.bindings.len(), original.bindings.len());
        assert_eq!(subject_typing(&fresh), subject_typing(&original));

        let names: Vec<_> = fresh
            .bindings
            .iter()
            .map(|binding| binding.var.name.as_str())
            .collect();

        assert_eq!(names, vec!["number", "reply", "count"]);

        let ids: BTreeSet<_> = fresh
            .bindings
            .iter()
            .map(|binding| binding.var.id)
            .collect();

        assert_eq!(ids.len(), original.bindings.len());
        assert!(ids.iter().all(|id| *id > program.max_id));
        assert_eq!(original, snapshot);
    }

    #[test]
    fn repeated_context_copies_and_local_allocations_share_one_id_counter() {
        let program = program(&["main"]);
        let mut state = CompilationState::new(&program);
        let context = signature_context();

        let before = state.fresh_local("number");
        let first = state.fresh_context(&context);
        let second = state.fresh_context(&context);
        let after = state.fresh_local("number");

        let mut ids = vec![before.id, after.id];

        ids.extend(first.bindings.iter().map(|binding| binding.var.id));
        ids.extend(second.bindings.iter().map(|binding| binding.var.id));

        let unique: BTreeSet<_> = ids.iter().copied().collect();

        assert_eq!(unique.len(), 8);
        assert!(ids.iter().all(|id| *id > program.max_id));
        assert_eq!(state.max_id, after.id);

        assert_eq!(first.bindings[0].var.name, second.bindings[0].var.name);
        assert_ne!(first.bindings[0].var, second.bindings[0].var);
    }

    #[test]
    fn handler_name_allocation_does_not_consume_local_ids() {
        let program = program(&["main", "match_fail_0"]);
        let mut state = CompilationState::new(&program);

        let first_handler = state.fresh_def_name();
        let local = state.fresh_local("x");
        let second_handler = state.fresh_def_name();
        let fresh = state.fresh_context(&signature_context());

        assert_eq!(first_handler.name, "match_fail_1");
        assert_eq!(second_handler.name, "match_fail_2");
        assert_eq!(local.id, 41);
        assert_eq!(fresh.bindings[0].var.id, 42);
        assert_eq!(state.max_id, 44);
    }

    #[test]
    fn empty_context_does_not_allocate_a_subject_binder() {
        let program = program(&["main"]);
        let mut state = CompilationState::new(&program);

        let fresh = state.fresh_context(&TypingContext::default());

        assert_eq!(fresh, TypingContext::default());
        assert_eq!(state.max_id, program.max_id);
        assert_eq!(state.fresh_local("x").id, 41);
    }
}

#[cfg(test)]
mod lifting_tests {
    use super::*;
    use crate::pattern_compilation::failure::{FailureTarget, free_context};
    use crate::syntax::arguments::Argument;
    use crate::syntax::statements::print::PrintI64;
    use crate::syntax::*;
    use crate::traits::Subst;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    fn id(name: &str, number: ID) -> Identifier {
        Identifier {
            name: name.to_string(),
            id: number,
        }
    }

    fn p(name: &str, number: ID) -> Term<Prd> {
        Term::XVar(XVar {
            prdcns: Prd,
            var: id(name, number),
            ty: Ty::I64,
        })
    }

    fn c(name: &str, number: ID) -> Term<Cns> {
        Term::XVar(XVar {
            prdcns: Cns,
            var: id(name, number),
            ty: Ty::I64,
        })
    }

    fn integer(value: i64) -> Term<Prd> {
        Term::Literal(Literal { lit: value })
    }

    fn exit(value: i64) -> Statement {
        Statement::Exit(Exit {
            arg: Rc::new(integer(value)),
            ty: Ty::I64,
        })
    }

    fn cut(producer: Term<Prd>, consumer: Term<Cns>) -> Statement {
        Statement::Cut(Cut {
            producer: Rc::new(producer),
            consumer: Rc::new(consumer),
            ty: Ty::I64,
        })
    }

    fn print(arg: Term<Prd>, next: Statement) -> Statement {
        Statement::PrintI64(PrintI64 {
            newline: true,
            arg: Rc::new(arg),
            next: Rc::new(next),
        })
    }

    fn program(body: Statement) -> Prog {
        Prog {
            defs: vec![Def {
                name: id("main", 0),
                context: TypingContext {
                    bindings: vec![
                        ContextBinding {
                            var: id("k", 3),
                            chi: Chirality::Cns,
                            ty: Ty::I64,
                        },
                        ContextBinding {
                            var: id("a", 1),
                            chi: Chirality::Prd,
                            ty: Ty::I64,
                        },
                        ContextBinding {
                            var: id("b", 2),
                            chi: Chirality::Prd,
                            ty: Ty::I64,
                        },
                        ContextBinding {
                            var: id("unused", 100),
                            chi: Chirality::Prd,
                            ty: Ty::I64,
                        },
                    ],
                },
                body,
            }],
            data_types: vec![DataDeclaration {
                dat: Data,
                name: id("Box", 0),
                xtors: vec![CtorSig {
                    xtor: Data,
                    name: id("Boxed", 0),
                    args: TypingContext {
                        bindings: vec![ContextBinding {
                            var: id("field", 0),
                            chi: Chirality::Prd,
                            ty: Ty::I64,
                        }],
                    },
                }],
            }],
            codata_types: vec![],
            max_id: 100,
        }
    }

    fn as_call(target: &FailureTarget) -> &Call {
        match target {
            FailureTarget::Call(call) => call,
            FailureTarget::Impossible => {
                panic!("Expected a generated handler call")
            }
        }
    }

    /// Applies Core's parameter substitution to a generated handler body.
    fn instantiate(handler: &Def, call: &Call) -> Statement {
        assert_eq!(handler.name, call.name);
        assert_eq!(handler.context.bindings.len(), call.args.entries.len());

        let mut producers = vec![];
        let mut consumers = vec![];

        for (binding, argument) in handler.context.bindings.iter().zip(&call.args.entries) {
            match (&binding.chi, argument) {
                (Chirality::Prd, Argument::Producer(term)) => {
                    producers.push((binding.var.clone(), term.clone()));
                }
                (Chirality::Cns, Argument::Consumer(term)) => {
                    consumers.push((binding.var.clone(), term.clone()));
                }
                _ => panic!("Handler parameter and argument chiralities differ"),
            }
        }

        handler.body.clone().subst_sim(&producers, &consumers)
    }

    fn assert_rewritten_program_is_well_typed(
        original: &Prog,
        state: &CompilationState,
        target: &FailureTarget,
    ) {
        assert_eq!(crate::typing::check_program(original), Ok(()));

        let mut rewritten = original.clone();
        rewritten.defs[0].body = target.emit();
        rewritten.defs.extend(state.generated_defs.clone());
        rewritten.max_id = state.max_id;

        assert_eq!(crate::typing::check_program(&rewritten), Ok(()));
    }

    #[test]
    fn lifting_passes_original_atoms_and_renames_all_free_occurrences() {
        let body = print(p("a", 1), cut(p("a", 1), c("k", 3)));
        let original = program(body.clone());
        let mut state = CompilationState::new(&original);

        let target = state.lift_failure(body.clone());
        let call = as_call(&target);

        assert_eq!(state.generated_defs.len(), 1);
        let handler = &state.generated_defs[0];

        assert_eq!(
            call.args.entries,
            vec![Argument::Producer(p("a", 1)), Argument::Consumer(c("k", 3)),]
        );
        assert_eq!(handler.context.bindings.len(), 2);

        let ids: BTreeSet<_> = handler
            .context
            .bindings
            .iter()
            .map(|binding| binding.var.id)
            .collect();

        assert_eq!(ids.len(), 2);
        assert!(ids.iter().all(|id| *id > original.max_id));
        assert_eq!(free_context(&handler.body), handler.context);
        assert_eq!(instantiate(handler, call), body);
        assert_eq!(target.emit(), Statement::Call(call.clone()));

        assert_rewritten_program_is_well_typed(&original, &state, &target);
    }

    #[test]
    fn closed_fallback_needs_no_parameters_or_arguments() {
        let body = exit(7);
        let original = program(body.clone());
        let mut state = CompilationState::new(&original);

        let target = state.lift_failure(body.clone());
        let call = as_call(&target);
        let handler = &state.generated_defs[0];

        assert!(call.args.entries.is_empty());
        assert!(handler.context.bindings.is_empty());
        assert_eq!(state.max_id, original.max_id);
        assert_eq!(instantiate(handler, call), body);

        assert_rewritten_program_is_well_typed(&original, &state, &target);
    }

    #[test]
    fn flat_case_fields_are_not_captured_and_call_metadata_is_preserved() {
        let box_type = Ty::Decl(id("Box", 0));

        let body = Statement::Cut(Cut {
            producer: Rc::new(Term::Xtor(Xtor {
                prdcns: Prd,
                name: id("Boxed", 0),
                args: Arguments {
                    entries: vec![Argument::Producer(p("a", 1))],
                },
                ty: box_type.clone(),
            })),
            consumer: Rc::new(Term::XCase(XCase {
                prdcns: Cns,
                clauses: vec![Clause {
                    prdcns: Cns,
                    xtor: id("Boxed", 0),
                    context: TypingContext {
                        bindings: vec![ContextBinding {
                            var: id("local", 4),
                            chi: Chirality::Prd,
                            ty: Ty::I64,
                        }],
                    },
                    body: Rc::new(cut(p("local", 4), c("k", 3))),
                }],
                ty: box_type.clone(),
            })),
            ty: box_type.clone(),
        });

        let original = program(body.clone());
        let mut state = CompilationState::new(&original);

        let target = state.lift_failure(body.clone());
        let call = as_call(&target);
        let handler = &state.generated_defs[0];

        assert_eq!(handler.context.bindings.len(), 2);
        assert_eq!(
            call.args.entries,
            vec![Argument::Producer(p("a", 1)), Argument::Consumer(c("k", 3)),]
        );
        assert_eq!(call.ty, box_type);
        assert_eq!(instantiate(handler, call), body);

        assert_rewritten_program_is_well_typed(&original, &state, &target);
    }

    #[test]
    fn lifting_preserves_inner_mu_tilde_bindings() {
        let inner = Term::Mu(Mu {
            prdcns: Cns,
            variable: id("a", 4),
            statement: Rc::new(cut(p("a", 4), c("k", 3))),
            ty: Ty::I64,
        });

        let body = print(p("a", 1), cut(integer(0), inner));
        let original = program(body.clone());
        let mut state = CompilationState::new(&original);

        let target = state.lift_failure(body.clone());
        let call = as_call(&target);
        let handler = &state.generated_defs[0];

        assert_eq!(handler.context.bindings.len(), 2);
        assert_eq!(instantiate(handler, call), body);

        assert_rewritten_program_is_well_typed(&original, &state, &target);
    }

    #[test]
    fn lifting_preserves_inner_mu_bindings() {
        let inner = Term::Mu(Mu {
            prdcns: Prd,
            variable: id("k", 5),
            statement: Rc::new(cut(p("a", 1), c("k", 5))),
            ty: Ty::I64,
        });

        let body = cut(inner, c("k", 3));
        let original = program(body.clone());
        let mut state = CompilationState::new(&original);

        let target = state.lift_failure(body.clone());
        let call = as_call(&target);
        let handler = &state.generated_defs[0];

        assert_eq!(handler.context.bindings.len(), 2);
        assert_eq!(instantiate(handler, call), body);

        assert_rewritten_program_is_well_typed(&original, &state, &target);
    }

    #[test]
    fn lifting_a_handler_call_forwards_its_dependencies() {
        let body = cut(p("a", 1), c("k", 3));
        let original = program(body.clone());
        let mut state = CompilationState::new(&original);

        let first = state.lift_failure(body.clone());
        let second = state.lift_failure(first.emit());
        let call = as_call(&second);

        assert_eq!(state.generated_defs.len(), 2);

        let first_call_statement = instantiate(&state.generated_defs[1], call);

        assert_eq!(first_call_statement, first.emit());

        let Statement::Call(first_call) = first_call_statement else {
            panic!("Expected a call to the earlier failure handler");
        };

        assert_eq!(instantiate(&state.generated_defs[0], &first_call,), body);

        assert_rewritten_program_is_well_typed(&original, &state, &second);
    }

    #[test]
    fn repeated_lifting_uses_distinct_names_and_parameter_ids() {
        let body = cut(p("a", 1), c("k", 3));
        let mut original = program(body.clone());

        original.defs.push(Def {
            name: id("match_fail_0", 0),
            context: TypingContext::default(),
            body: exit(0),
        });

        let mut state = CompilationState::new(&original);

        let first = state.lift_failure(body.clone());
        let second = state.lift_failure(body);
        let first_call = as_call(&first);
        let second_call = as_call(&second);

        assert_ne!(first_call.name, second_call.name);
        assert_ne!(first_call.name.name, "match_fail_0");
        assert_ne!(second_call.name.name, "match_fail_0");

        let ids: BTreeSet<_> = state
            .generated_defs
            .iter()
            .flat_map(|def| def.context.bindings.iter().map(|binding| binding.var.id))
            .collect();

        assert_eq!(ids.len(), 4);
        assert!(ids.iter().all(|id| *id > original.max_id));

        assert_rewritten_program_is_well_typed(&original, &state, &second);
    }

    #[test]
    fn impossible_emits_a_closed_well_typed_nonzero_exit() {
        let target = FailureTarget::Impossible;
        let emitted = target.emit();
        let original = program(exit(0));
        let state = CompilationState::new(&original);

        let Statement::Exit(exit) = &emitted else {
            panic!("Expected an exit for the impossible failure target");
        };

        let Term::Literal(literal) = exit.arg.as_ref() else {
            panic!("Expected an integer exit code");
        };

        assert_ne!(literal.lit, 0);
        assert!(free_context(&emitted).bindings.is_empty());

        assert_rewritten_program_is_well_typed(&original, &state, &target);
    }
}

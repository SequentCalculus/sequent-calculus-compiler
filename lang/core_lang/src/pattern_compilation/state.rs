//! Mutable bookkeeping for Core pattern compilation.

use std::collections::BTreeSet;

use crate::syntax::{ContextBinding, Def, ID, Identifier, Prog, TypingContext, fresh_identifier};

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

use axcut::syntax::Statement::{Call, Exit, Invoke, Switch};
use axcut::syntax::names::fresh_identifier;
use axcut::syntax::statements::{Call as CallStmt, Clause, Switch as SwitchStmt};
use axcut::syntax::{ContextBinding, Def, ID, Identifier, Statement, TypingContext};
use axcut::traits::substitution::Subst;
use axcut::traits::typed_free_vars::TypedFreeVars;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

pub struct GlobalSwitch {
    pub scrutinee_pos: usize,
    pub param_ids: Vec<ID>,
    pub clauses: Vec<Clause>,
}

pub struct Lifter {
    pub global_switches: HashMap<Identifier, GlobalSwitch>,
    pub max_id: usize,
    pub join_points: HashSet<Identifier>,
}

impl Lifter {
    pub fn lift_global_switches(&mut self, defs: &mut Vec<Def>) {
        let mut lifted_clauses = Vec::new();
        for def in defs.iter_mut() {
            if let Switch(switch) = &mut def.body {
                let lifted = self.lift_global_switch(switch, &def.name, &def.context);
                lifted_clauses.extend(lifted);
            }
        }
        defs.extend(lifted_clauses);
    }

    fn lift_global_switch(
        &mut self,
        switch: &mut SwitchStmt,
        name: &Identifier,
        context: &TypingContext,
    ) -> Vec<Def> {
        let mut lifted = Vec::new();
        let clauses_to_lift = std::mem::take(&mut switch.clauses);
        switch.clauses = self.lift_clauses(clauses_to_lift, &mut lifted);
        let param_ids: Vec<usize> = context.iter_ids().collect();
        let scrutinee_pos = param_ids
            .iter()
            .position(|id| *id == switch.var.id)
            .unwrap();
        let info = GlobalSwitch {
            scrutinee_pos,
            param_ids,
            clauses: switch.clauses.clone(),
        };
        self.global_switches.insert(name.clone(), info);
        lifted
    }

    pub fn lift_creates(&mut self, defs: &mut Vec<Def>) {
        let mut lifted = Vec::new();
        for def in defs.iter_mut() {
            self.lift_creates_in(&mut def.body, &mut lifted);
        }
        defs.extend(lifted);
    }

    fn lift_creates_in(&mut self, stmt: &mut Statement, lifted: &mut Vec<Def>) {
        match stmt {
            Statement::Substitute(_) => panic!("Optimizations only before linearize"),
            Statement::Create(create) => {
                for clause in create.clauses.iter_mut() {
                    self.lift_creates_in(Rc::make_mut(&mut clause.body), lifted);
                }
                let clauses = std::mem::take(&mut create.clauses);
                create.clauses = self.lift_clauses(clauses, lifted);
                self.lift_creates_in(Rc::make_mut(&mut create.next), lifted)
            }
            Statement::Let(l) => self.lift_creates_in(Rc::make_mut(&mut l.next), lifted),
            Statement::Switch(switch) => {
                for clause in switch.clauses.iter_mut() {
                    self.lift_creates_in(Rc::make_mut(&mut clause.body), lifted);
                }
            }
            Statement::Literal(lit) => self.lift_creates_in(Rc::make_mut(&mut lit.next), lifted),
            Statement::Op(op) => self.lift_creates_in(Rc::make_mut(&mut op.next), lifted),
            Statement::PrintI64(print) => {
                self.lift_creates_in(Rc::make_mut(&mut print.next), lifted)
            }
            Statement::IfC(ifc) => {
                self.lift_creates_in(Rc::make_mut(&mut ifc.thenc), lifted);
                self.lift_creates_in(Rc::make_mut(&mut ifc.elsec), lifted)
            }
            Statement::Call(_)
            | Statement::Invoke(_)
            | Statement::Exit(_)
            | Statement::Unreachable(_) => {}
        }
    }

    fn lift_clauses(&mut self, clauses: Vec<Clause>, lifted: &mut Vec<Def>) -> Vec<Clause> {
        clauses
            .into_iter()
            .map(|clause| self.lift_clause(clause, lifted))
            .collect()
    }

    fn lift_clause(&mut self, mut clause: Clause, lifted: &mut Vec<Def>) -> Clause {
        let body = Rc::unwrap_or_clone(clause.body);
        match body {
            Call(_) | Exit(_) | Invoke(_) => {
                clause.body = Rc::new(body);
                clause
            }
            body => {
                let lifted_ident = fresh_identifier(&mut self.max_id, "lifted_clause");
                let mut required_context = BTreeSet::new();
                body.typed_free_vars(&mut required_context);
                let old_ids: Vec<usize> = required_context.iter().map(|bind| bind.var.id).collect();
                let uniquified_params: Vec<ContextBinding> = required_context
                    .iter()
                    .map(|bind| {
                        let mut uniq = bind.clone();
                        uniq.var = fresh_identifier(&mut self.max_id, &uniq.var.name);
                        uniq
                    })
                    .collect();
                let lifted_context: TypingContext = uniquified_params.into();
                let subst: Vec<(usize, Identifier)> = old_ids
                    .into_iter()
                    .zip(lifted_context.iter_vars_cloned())
                    .collect();
                let mut subst_body = body.subst_sim(&subst);

                if let Switch(switch) = &mut subst_body {
                    let lifted_clauses =
                        self.lift_global_switch(switch, &lifted_ident, &lifted_context);
                    lifted.extend(lifted_clauses);
                }

                let def = Def {
                    name: lifted_ident.clone(),
                    context: lifted_context,
                    body: subst_body,
                };
                lifted.push(def);
                self.join_points.insert(lifted_ident.clone());

                let call = Call(CallStmt {
                    label: lifted_ident,
                    args: TypingContext {
                        bindings: required_context.into_iter().collect(),
                    },
                });
                clause.body = call.into();
                clause
            }
        }
    }
}

#[cfg(test)]
mod tests {

    use axcut_macros::{bind, call, clause, def, exit, id, lit, sum, switch, ty};
    use crate::test_utils::assert_alpha_eq;

    use super::*;

    #[test]
    fn lifts_global_switch() {
        #[rustfmt::skip]
        let clause_a = clause!(id!("A", 1), [],
            lit!(1, id!("y", 2),
            sum!(id!("y", 2), id!("n", 3), id!("r", 4),
            exit!(id!("r", 4))))
        );
        #[rustfmt::skip]
        let lifted_clause_a = def!(id!("lifted_clause", 1), [(bind!(id!("n", 5)))],
            lit!(1, id!("y", 6),
            sum!(id!("y", 6), id!("n", 5), id!("r", 7),
            exit!(id!("r", 7))))
        );
        let clause_b = || clause!(id!("B", 8), [], exit!(id!("n", 3)));
        #[rustfmt::skip]
        let clause_c = clause!(id!("C", 9), [bind!(id!("c", 10))],
            sum!(id!("c", 10), id!("n", 3), id!("z", 11),
            exit!(id!("z", 11)))
        );
        #[rustfmt::skip]
        let lifted_clause_c = def!(id!("lifted_clause", 2), [bind!(id!("c", 12)), bind!(id!("n", 13))],
            sum!(id!("c", 12), id!("n", 13), id!("z", 14),
            exit!(id!("z", 14)))
        );

        let t = || ty!(id!("T"));
        let switch = switch!(id!("x", 15), t(), [
            clause_a,
            clause_b(),
            clause_c
        ]);
        #[rustfmt::skip]
        let lifted_switch = switch!(id!("x", 15), t(), [
            clause!(id!("A", 1), [],
                call!(id!("lifted_clause", 1), [bind!(id!("n", 3))])),
            clause_b(),
            clause!(id!("C", 9), [bind!(id!("c", 10))],
                call!(id!("lifted_clause", 2), [bind!(id!("c", 10)), bind!(id!("n", 3))]))
        ]);
        let global_switch_id = || id!("global_switch", 3);
        let x_param = || bind!(id!("x", 15));
        let n_param = || bind!(id!("n", 3));
        let def = def!(global_switch_id(), [x_param(), n_param()], switch);
        let lifted_def = def!(global_switch_id(), [x_param(), n_param()], lifted_switch);
        let mut defs = vec![def];
        let expected = vec![lifted_def, lifted_clause_a, lifted_clause_c];

        let mut lifter = Lifter {
            global_switches: HashMap::new(),
            max_id: 15,
            join_points: HashSet::new()
        };

        lifter.lift_global_switches(&mut defs);

        assert_eq!(lifter.global_switches.len(), 1);
        let entry = lifter.global_switches.get(&global_switch_id()).expect("Global switch not registered");
        assert_eq!(entry.clauses.len(), 3);
        assert_eq!(entry.param_ids, vec![x_param().var.id, n_param().var.id]);
        assert_eq!(entry.scrutinee_pos, 0);
        assert_eq!(lifter.join_points.len(), 2);
        assert_alpha_eq(&defs, &expected);
    }
}

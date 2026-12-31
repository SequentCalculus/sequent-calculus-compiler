use std::rc::Rc;

use crate::eliminate::{Eliminate, EliminateState, flow::Value::Lit};
use axcut::syntax::statements::{BinOp, Literal, Op, Statement};

fn eval(op: &BinOp, fst: i64, snd: i64) -> Option<i64> {
    match op {
        BinOp::Sum => Some(fst.wrapping_add(snd)),
        BinOp::Sub => Some(fst.wrapping_sub(snd)),
        BinOp::Prod => Some(fst.wrapping_mul(snd)),
        // Division by zero and overflow are left to the specific runtime for these
        BinOp::Div => fst.checked_div(snd),
        BinOp::Rem => fst.checked_rem(snd),
    }
}

impl Eliminate for Op {
    type Target = Statement;
    fn eliminate(mut self, state: &mut EliminateState) -> Self::Target {
        if let Lit(fst) = **state.value_of(self.fst.id)
            && let Lit(snd) = **state.value_of(self.snd.id)
            && let Some(lit) = eval(&self.op, fst, snd)
        {
            let literal = Literal {
                lit,
                var: self.var.clone(),
                next: self.next,
                free_vars_next: None,
            };
            state.flow.insert(self.var.id, Rc::new(Lit(lit)));
            return literal.eliminate(state).into();
        }

        self.next = self.next.eliminate(state);
        self.into()
    }
}

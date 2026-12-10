use crate::eliminate::{Eliminate, EliminateState};
use axcut::syntax::statements::{IfC, Statement, ifc::IfSort};
use std::rc::Rc;

fn compare(sort: IfSort, fst: i64, snd: i64) -> bool {
    match sort {
        IfSort::Equal => fst == snd,
        IfSort::NotEqual => fst != snd,
        IfSort::Less => fst < snd,
        IfSort::LessOrEqual => fst <= snd,
        IfSort::Greater => fst > snd,
        IfSort::GreaterOrEqual => fst >= snd,
    }
}

impl Eliminate for IfC {
    type Target = Statement;
    fn eliminate(mut self, state: &mut EliminateState) -> Self::Target {
        let snd = match &self.snd {
            None => Some(0),
            Some(snd) => state.known_lit(snd),
        };
        if let Some(fst) = state.known_lit(&self.fst)
            && let Some(snd) = snd
        {
            let branch = if compare(self.sort, fst, snd) {
                self.thenc
            } else {
                self.elsec
            };
            return Rc::unwrap_or_clone(branch.eliminate(state));
        }

        self.thenc = self.thenc.eliminate(state);
        self.elsec = self.elsec.eliminate(state);
        self.into()
    }
}

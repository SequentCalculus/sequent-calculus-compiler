use std::{cell::Cell, rc::Rc};

mod length;
pub mod program;
mod uniquify_bound_vars;
mod def;
mod statements;

#[derive(Clone)]
struct AllowedGrowth {
    // Making use of Rc<Cell> makes budgets mutably shareable between branches/clauses
    remaining: Rc<Cell<i32>>,
}

impl AllowedGrowth {
    fn new(init: i32) -> AllowedGrowth {
        AllowedGrowth {
            remaining: Rc::new(Cell::new(init)),
        }
    }

    fn sub(&self, by: i32) {
        self.remaining.replace(self.remaining.get() - by);
    }

    fn get(&self) -> i32 {
        self.remaining.get()
    }
}

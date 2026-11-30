use std::{cell::Cell, rc::Rc};

mod length;
pub mod program;
mod uniquify_bound_vars;

#[derive(Clone)]
struct Budget {
    // Making use of Rc<Cell> makes budgets mutably shareable between branches/clauses
    remaining: Rc<Cell<i32>>,
}

impl Budget {
    fn new(init: i32) -> Budget {
        Budget {
            remaining: Rc::new(Cell::new(init)),
        }
    }

    fn decr(&self, by: i32) {
        self.remaining.replace(self.remaining.get() - by);
    }

    fn get(&self) -> i32 {
        self.remaining.get()
    }
}

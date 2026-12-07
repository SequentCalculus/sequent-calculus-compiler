mod dead_bindings;
mod function_usages;
pub mod program;

#[derive(Debug, PartialEq)]
pub enum Usage {
    Once,
    Multiple,
}

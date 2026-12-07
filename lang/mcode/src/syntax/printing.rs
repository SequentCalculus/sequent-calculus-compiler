//! This module contains helpers shared by the printers of the mcode syntax.

use printer::tokens::COMMA;
use printer::{Alloc, Builder, DocAllocator, Print, PrintCfg};

/// This function joins documents with commas without ever breaking the line. mcode separates
/// statements by line breaks, so a statement must stay on a single line, no matter how long it is.
/// - `docs` are the documents to join.
/// - `alloc` is the document allocator.
pub(crate) fn comma_separated_docs<'a>(
    docs: impl IntoIterator<Item = Builder<'a>>,
    alloc: &'a Alloc<'a>,
) -> Builder<'a> {
    alloc.intersperse(docs, alloc.text(COMMA).append(alloc.space()))
}

/// This function prints a list separated by commas without ever breaking the line, see
/// [`comma_separated_docs`].
/// - `items` is the list to print.
/// - `cfg` is the printer configuration.
/// - `alloc` is the document allocator.
pub(crate) fn comma_separated<'a, T: Print>(
    items: &'a [T],
    cfg: &PrintCfg,
    alloc: &'a Alloc<'a>,
) -> Builder<'a> {
    comma_separated_docs(items.iter().map(|item| item.print(cfg, alloc)), alloc)
}

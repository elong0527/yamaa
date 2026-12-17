/// What a named intermediate reads: a declared input or pair relation, by
/// its position after the inputs (LOOKUP-27).
#[derive(Clone, Copy, Debug)]
pub(super) enum Relation {
    Input(usize),
    SelfRows,
    Pair,
}

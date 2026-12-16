# yamaa-adapters

An internal crate of [yamaa](https://elong0527.github.io/yamaa/): the readers,
writers and resolvers of the engine.

Depend on the [`yamaa`](https://crates.io/crates/yamaa) crate instead. This
crate has no stable interface: its `pub` items are visibility for yamaa's own
workspace, any release may change them, and each release of `yamaa` requires
the exact version of this crate it was released with.

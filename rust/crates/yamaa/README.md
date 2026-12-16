# yamaa

The Rust interface of [yamaa](https://elong0527.github.io/yamaa/), which builds
SDTM and ADaM datasets and Define-XML from YAML specifications. The Python and
R packages and the `yamaa` command line are built on this crate.

```sh
cargo add yamaa
```

Configure one `Engine` and call its use cases: check, run and save,
submission and resolve. All file access goes through a resolver; local files
are the default, and a `MemoryResolver` serves bytes and Arrow tables held in
memory. The crate documentation carries a runnable example for each use case.

## Features

The format features `yaml`, `parquet`, `readstat` and `odm`, and `arrow`, the
Arrow form of tables, are all on by default, and the crate builds with any
combination of them. With no format feature the CSV route remains.

```sh
cargo add yamaa --no-default-features --features yaml,parquet
```

`readstat` compiles the bundled ReadStat C sources that read SAS files, and
`parquet` the zstd library that `zstd-sys` bundles, so both need a C compiler.
The crate builds with Rust 1.82 or later.

## Stability

From yamaa 1.0.0, every 1.x release keeps the public items of this crate; the
[stability contract](https://github.com/elong0527/yamaa/blob/main/rust/interface/README.md#stability-contract)
says what that covers. The hidden `host_internal` module is the seam that
yamaa's own host bindings share with this crate and is not covered. Nor are
`yamaa-core`, `yamaa-adapters` and `yamaa-application`, the crates this one is
built from: each release of `yamaa` requires the exact version of them it was
released with.

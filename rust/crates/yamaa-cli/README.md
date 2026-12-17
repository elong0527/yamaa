# yamaa-cli

The `yamaa` command line of [yamaa](https://elong0527.github.io/yamaa/), which
builds SDTM and ADaM datasets and Define-XML from YAML specifications.

```sh
cargo install yamaa-cli --locked
```

installs the `yamaa` binary; `yamaa --help` lists its commands. `--locked`
builds with the dependency versions that the release was qualified with. The
build compiles the bundled ReadStat and zstd C sources, so it needs a C
compiler, and Rust 1.82 or later.

Each [release](https://github.com/elong0527/yamaa/releases) also carries
prebuilt binaries, and the Python and R packages run the same commands, as
`yamaa.cli` and `yamaa_cli()`.

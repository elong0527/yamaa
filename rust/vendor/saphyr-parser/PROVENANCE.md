# saphyr-parser 0.2.1, vendored as yamaa-saphyr-parser

Source: the crates.io `saphyr-parser` 0.2.1 release, corresponding to
[saphyr v0.2.1](https://github.com/saphyr-rs/saphyr/tree/1583482c4f08f3c14caea0e2f1a8526950fb0eff/parser).
The upstream release commit is `1583482c4f08f3c14caea0e2f1a8526950fb0eff`.

All `src` files are the released bytes except `src/scanner.rs`,
`src/parser.rs` and the three input files that the raw NUL port below
changes; `src/scanner.rs` also carries the two upstream ports after it.
`compact-flow-pairs.patch` records yamaa's own `src/scanner.rs`
change, against the release's `parser/src/scanner.rs`:
mapping-start and implicit-pair state follow each flow collection level, so a
comma in a nested mapping does not close the outer compact pair. No parser API
or dependency was changed. This fixes yamaa #2196. `src/parser.rs` differs only
in the hidden import line of its one doc example, which names the renamed
library.

The source changes of upstream commit
[`2674517b0845a5c010059a349ff8ef24032cfb74`](https://github.com/saphyr-rs/saphyr/commit/2674517b0845a5c010059a349ff8ef24032cfb74)
(saphyr#135), released in saphyr v0.2.2, are ported unchanged to `src/input.rs`,
`src/input/buffered.rs`, `src/input/str.rs` and `src/scanner.rs`. The scanner
refuses a raw NUL character with "found unprintable character" where 0.2.1
took it as the end of the stream and dropped what followed. The new
`Input::peek_opt`, a required method of the public `Input` trait, tells that
character apart from the end-of-input padding. This fixes yamaa #3125.

Two later upstream commits are ported to `src/scanner.rs`, each as a patch
against the file before it that holds the commit's `parser/src/scanner.rs`
change unchanged, at the vendored file's line numbers. Commit
[`87331f08678e1e96f0c1c1b44d3ed8403c734057`](https://github.com/saphyr-rs/saphyr/commit/87331f08678e1e96f0c1c1b44d3ed8403c734057)
(saphyr#143, released in saphyr-parser 0.3.0) is `empty-block-scalar.patch`:
an empty literal or folded block scalar at the end of the input is `""` where
0.2.1 read `"\n"`, because YAML 1.2.2 (8.1.1.2) does not count the line break
that ends the header line as content; with keep chomping, only the breaks after
the header line remain. This fixes yamaa #4939. Commit
[`f19059f0708892ef12b9a4ee4a594fff93a2a949`](https://github.com/saphyr-rs/saphyr/commit/f19059f0708892ef12b9a4ee4a594fff93a2a949)
is `flow-state-errors.patch`: the scanner's simple-key and flow-level reads,
including the two `expect("flow level")` calls of `compact-flow-pairs.patch`,
return a `ScanError` where they would panic. No input is known to reach them,
so the change is defensive. Neither commit's changelog entry or test is
vendored; yamaa's decoder fixture
`rust/crates/yamaa-adapters/tests/fixtures/yaml_decode.json` pins the empty
block scalars.

Release 0.2.2 changes no other parser source, so the three input files are its
bytes and `src/scanner.rs` is its file with `compact-flow-pairs.patch`,
`empty-block-scalar.patch` and `flow-state-errors.patch` applied in that order.
Porting the commits, rather than vendoring a later release, keeps the crate's
version and every reference to it.

`Cargo.toml` retains the released version, features and dependency
requirements, with upstream tools, benchmarks and development dependencies
omitted. It declares edition 2021 and `rust-version` 1.82.0, yamaa's minimum,
where the release declares edition 2024 and 1.85.0; the sources compile
unchanged under both. It names the package `yamaa-saphyr-parser` and the library
`yamaa_saphyr_parser`, so a graph that already holds a published
`saphyr-parser` gets a distinct crate rather than a second copy under the same
name: no duplicate package and no rustdoc output collision (#2825).
`rustfmt.toml` keeps the release's 2024 formatting style for these sources,
which `cargo fmt --all` in `rust/` formats as a path dependency.
`tests/compact_flow_pairs.rs` adds independent expected event streams and
string/iterator parity controls. `tests/raw_nul.rs` holds, unchanged, the two
tests that commit `2674517b` adds to upstream's `parser/tests/issues.rs`, over
the same parity check in place of upstream's `run_parser`. Run them with
`cargo test --locked -p yamaa-saphyr-parser --test compact_flow_pairs --test raw_nul`
from `rust/` (the crate is excluded from the five owned workspace members). CI
also runs both from the outside workspace in `rust/tests/embedder`, and the
compact-flow controls through the facade as well.

All four files in `LICENSES` retain the release's original license bytes.
The license directory uses a visible name so R source-package checks admit
the complete notices; only license links in `README.md` and `LICENSE` were
updated for this relocation. Redistributions must include licenses from both
Chen Yuheng and Ethiraric. The Python wheel and installed R package include
both MIT notices in `LICENSE-YAML.txt`; source packages retain both licensing
options.

crates.io receives this crate as `yamaa-saphyr-parser` from yamaa 1.0.0
(#5522), because a published `yamaa-adapters` cannot depend on a path. The
manifest's `description` says there what the crate is and sends every other
project to upstream's `saphyr-parser`, its `readme` is this file, and its
`repository` stays upstream's, which yamaa's component inventory reads as the
origin of these sources. The version is the one thing crates.io does not
receive as it stands here. This crate keeps 0.2.1 while its source takes the
ports above from one yamaa release to the next, and a version on crates.io is
permanent, so `tools/staging/crates_io.py` publishes it with every yamaa
release under that release's version: the staged manifest, the adapters'
requirement and the lock carry `X.Y.Z` where the checkout carries 0.2.1. The
notices and the inventory name it by 0.2.1, the upstream release whose
source this is.

`yamaa-adapters` depends on this crate by path, requiring exactly version
0.2.1. A path dependency reaches every graph that builds the adapters,
including a project that embeds the facade by git or path; the crates.io
`[patch]` that 0.4.0 used applied only when yamaa's own workspace was the root
(#2929). The local release sources also keep locked native rebuilds
independent of a personal Git fork. Replace this crate after a released
upstream version passes the same decoder, host and source-package controls
(#2583).

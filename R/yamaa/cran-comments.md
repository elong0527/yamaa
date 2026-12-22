## Update from 0.6.2

This is version 1.0.0, an update of the 0.6.2 on CRAN. The 0.7.0, 0.8.0 and
0.9.0 releases in between were published on GitHub and PyPI only.

- From this version the interface is stable: no later 1.x release breaks it.
- New since 0.6.2: in-memory data-frame inputs, codelist decoding, project
  inheritance, calculated history through backward row reads, a time-of-day
  type, analysis results metadata, further Define-XML support, compressed
  Parquet output, concurrent execution with a `threads` argument, and the
  command line as `yamaa_cli()`. The fixed table size limits are removed.
- One contributor is added to `Authors@R`.
- The Windows build fixes from 0.6.2 are kept.

## Before submission

Not yet done for 1.0.0: the maintainer checks the unchanged release source
archive with win-builder (R-devel) and the macOS builder, and replaces this
section with their results.

## Test environments

- GitHub Actions: R 4.2.0, R-release and R-devel on Ubuntu 24.04, macOS 15
  (arm64) and Windows Server 2025.
- R-hub: the gcc16, gcc-asan, clang-asan and valgrind containers.

## R CMD check results

The release checks require 0 errors and 0 warnings, allowing only the two
notes explained below. The maintainer records the final results with the
release qualification before submission.

- `checking CRAN incoming feasibility ... NOTE`: SDTM and ADaM are standard
  abbreviations in clinical trials, expanded in DESCRIPTION. A check against
  an index that has not yet recorded 0.6.2 may also report a new submission.
  The tarball is about 7.6 MB, most of it the vendored Rust crates that the
  build compiles offline, without the sources of the features that no build
  enables.
- `checking installed package size ... NOTE`: the installation is about
  19 MB on Windows, 22 MB on macOS and 27 MB on Linux, almost all the
  statically linked Rust shared library. Symbols and Rust standard-library
  debug information are retained. Test inputs stay in `tests/` and are not
  installed.

## Rust

Installation uses preinstalled Cargo and rustc (>= 1.82.0); it never installs
a toolchain or downloads crates. Locked crate sources are bundled, with no
toolchain file or prebuilt executable code. Compilation uses at most two
Cargo jobs and writes only to the build and temporary directories.
`Authors@R`, `inst/AUTHORS`, license notices and `inst/COMPONENTS.tsv`
credit the bundled components and their copyright holders.

## Reverse dependencies

The maintainer rechecks reverse dependencies before submission.

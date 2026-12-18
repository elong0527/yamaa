"""Generate the component inventory that every package ships beside its notices.

The wheels carry python/COMPONENTS.tsv, and the Python source archive the same
inventory without its rust-std row (source_inventory); the R source package
carries R/yamaa/inst/COMPONENTS.tsv, and its configure step,
R/yamaa/tools/configure.R, appends a rust-std row for the rustc that compiles
the installation to the copy that R installs (installed_inventory). The
command-line archives carry rust/crates/yamaa-cli/COMPONENTS.tsv.

A host's inventory lists the components that its packages are built from:

- every package of the host's trimmed lock, which
  tools/staging/engine_bundle.py stages (#3030 D55), including the crates that
  only build scripts and procedural macros use and those that no supported
  target compiles;
- the C code that those crates compile from sources that they carry: ReadStat,
  vendored in yamaa-adapters, and the zstd library that zstd-sys bundles;
- for a host in BINARY_HOSTS, whose committed inventory is that of binary
  packages that the pinned toolchain builds, the Rust standard library of
  that toolchain, which those packages link. A source archive links the
  standard library of whatever toolchain builds it, so its inventory has no
  such row;
- for the command line (MUSL_HOSTS), the musl C library that the pinned
  toolchain bundles for the musl targets, which the command-line binaries
  for those targets alone link (#3030 D168).

It is tab-separated UTF-8 text with LF line endings: a header row, then one
row per component, sorted by name and version (the row that the R package's
configure step appends follows them), with these columns:

- name and version: the locked crate's, the C code's upstream release, or
  rust-std and the Rust release that rust/rust-toolchain.toml pins, or for
  the row that configure appends, the release that rustc reports, or musl
  and the release that MUSL in generate_third_party_notices.py pairs with
  that pinned toolchain;
- license: the license that yamaa relies on, as the notices choose it
  (generate_third_party_notices.relied_on); never a license that is offered
  but not relied on, so no row names a GNU license;
- source: crates.io for a registry crate; for a path crate, its directory in
  the yamaa repository, followed for a vendored copy of third-party code by
  the upstream repository and the commit that its provenance names; for
  bundled C code, the crate that bundles it; for the standard library, the
  Rust repository at the release's tag; for musl, its home and the
  standard library that bundles it;
- purpose: the crate's purpose in tools/packaging/crate_purposes.toml, or the
  C code's in VENDORED below, or the standard library's or musl's.

No column holds a digest (AGENTS.md, no content hashing).

The purposes of the crates that the host's binaries do not link start with
one of UNLINKED. Each host's LICENSE-THIRD-PARTY.txt must list exactly the
crates that the host's inventory marks as linked.

By default this checks the committed inventories against the trimmed locks,
the purposes, the locked crates' manifests, the provenance of the vendored
sources and the pinned toolchain, each host's notices against the crates
that its inventory marks as linked, and that the Python project lists
COMPONENTS.tsv among its license files. `--write` regenerates the committed
inventories. `--host <host>` writes the inventory of any host that
tools/staging/engine_bundle.py stages to standard output instead, for a
package whose inventory is not committed.
"""

import argparse
import re
import subprocess
import sys
import tempfile
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

from tools.ci import toolchain
from tools.packaging import check_crate_purposes as purposes
from tools.packaging import generate_third_party_notices as notices
from tools.packaging.generated import stale, store
from tools.staging import engine_bundle

NAME = notices.INVENTORY
COLUMNS = ("name", "version", "license", "source", "purpose")
REGISTRY = "crates.io"
BINARY_HOSTS = frozenset({"python", "cli"})
# rustup's name for the component that holds the standard library, and the
# license that yamaa relies on of its MIT OR Apache-2.0.
STANDARD_LIBRARY = "rust-std"
STANDARD_LIBRARY_LICENSE = "MIT"
RUST_REPOSITORY = "https://github.com/rust-lang/rust"
# R/yamaa/tools/configure.R writes INSTALLED_PURPOSE as
# STANDARD_LIBRARY_PURPOSE, and tools/tests/test_r_configure.py keeps the two
# texts equal.
BINARY_PURPOSE = (
    "the Rust standard library (core, alloc and std) of the pinned toolchain "
    "that builds this package, statically linked into its native code; "
    "LICENSE-THIRD-PARTY.txt carries its notices"
)
INSTALLED_PURPOSE = (
    "the Rust standard library (core, alloc and std) of the toolchain that "
    "compiled this package, statically linked into its native code; configure "
    "adds this row at installation with the version that rustc reports"
)
# The musl release is the one that MUSL in generate_third_party_notices.py
# pairs with the pinned toolchain, so another pinned toolchain stops the
# inventory, as it stops the notices, until the musl release is reviewed.
MUSL_HOSTS = frozenset({"cli"})
MUSL_LIBRARY = "musl"
MUSL_LICENSE = "MIT"
UPSTREAM_COMMIT = re.compile(r"The upstream release commit is `([0-9a-f]{40})`\.")
READSTAT_RELEASE = re.compile(
    r"ReadStat ([0-9]+(?:\.[0-9]+)+), upstream commit `([0-9a-f]{40})` from "
    r"<(https://[^>\s]+)>"
)
# A zstd-sys version names the zstd release it bundles as build metadata.
BUNDLED_ZSTD = re.compile(r"[^+]+\+zstd\.([0-9]+(?:\.[0-9]+)+)")
UNLINKED = ("build script:", "procedural macro:", "not compiled:")
NOTICE_HINT = (
    "Each LICENSE-THIRD-PARTY.txt lists the crates that its host's binding links: "
    "regenerate the notices with `python -m "
    "tools.packaging.generate_third_party_notices --write`, or begin the purpose "
    f"of a crate that no binary links in {purposes.LABEL} with "
    f"{', '.join(UNLINKED[:-1])} or {UNLINKED[-1]}"
)


@dataclass(frozen=True)
class Component:
    name: str
    version: str
    license: str
    source: str
    purpose: str


def directory_label(path):
    return path.resolve().relative_to(notices.WORKSPACE.parent.resolve()).as_posix()


def flat_text(path):
    return " ".join(path.read_text(encoding="utf-8").split())


def readstat(package):
    root = Path(package["manifest_path"]).parent / "vendor/readstat"
    match = READSTAT_RELEASE.search(flat_text(root / "README.md"))
    if match is None:
        raise ValueError(
            f"{directory_label(root)}/README.md must name the vendored release as "
            "'ReadStat <version>, upstream commit `<commit>` from <<repository>>'"
        )
    version, commit, repository = match.groups()
    return version, f"{directory_label(root)}, from {repository} at {commit}"


def bundled_zstd(package):
    match = BUNDLED_ZSTD.fullmatch(package["version"])
    if match is None:
        raise ValueError(
            f"zstd-sys {package['version']}: its version names no bundled zstd "
            "release as +zstd.<version>"
        )
    return match[1], f"bundled in zstd-sys {package['version']}"


@dataclass(frozen=True)
class Vendored:
    name: str
    crate: str
    license: str
    purpose: str
    provenance: Callable[[dict], tuple[str, str]]


VENDORED = (
    Vendored(
        name="ReadStat",
        crate="yamaa-adapters",
        license="MIT",
        purpose=(
            "SAS data set and transport file reading (the readstat feature): "
            "the SAS reader subset that yamaa-adapters compiles, with the later "
            "upstream fixes and the local changes that its README lists"
        ),
        provenance=readstat,
    ),
    Vendored(
        name="libzstd",
        crate="zstd-sys",
        # zstd is offered under BSD-3-Clause or GPL-2.0-only; yamaa relies on
        # BSD-3-Clause.
        license="BSD-3-Clause",
        purpose=(
            "the Zstandard C library that zstd-sys compiles and links: the zstd "
            "codec of Parquet pages (the parquet feature)"
        ),
        provenance=bundled_zstd,
    ),
)


def standard_library(release, purpose=BINARY_PURPOSE):
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", release):
        raise ValueError(
            f"rust/rust-toolchain.toml pins {release!r}, not a Rust release such "
            "as 1.99.1, which the binary packages' inventory names"
        )
    return Component(
        STANDARD_LIBRARY,
        release,
        STANDARD_LIBRARY_LICENSE,
        f"{RUST_REPOSITORY} at {release}",
        purpose,
    )


def musl_library(release):
    targets = " and ".join(notices.MUSL_TARGETS)
    return Component(
        MUSL_LIBRARY,
        notices.musl_release(release),
        MUSL_LICENSE,
        f"{notices.MUSL_HOME}, bundled in {STANDARD_LIBRARY} {release} for the "
        "musl targets",
        f"the C library that only the yamaa executables for {targets} link, "
        f"statically; their archives carry its notice, {notices.MUSL_NOTICE}",
    )


def crate_source(package):
    if package["source"] == notices.CRATES_IO:
        return REGISTRY
    directory = notices.source_label(package)
    root = Path(package["manifest_path"]).parent
    if root.resolve().parent != (notices.WORKSPACE / "vendor").resolve():
        return directory
    match = UPSTREAM_COMMIT.search(flat_text(root / "PROVENANCE.md"))
    repository = package.get("repository")
    if match is None or not repository:
        raise ValueError(
            f"{package['name']} {package['version']}: {directory}/PROVENANCE.md "
            "must name the upstream commit as 'The upstream release commit is "
            "`<commit>`.', and the crate's manifest its upstream repository"
        )
    return f"{directory}, from {repository} at {match[1]}"


def components(kept, metadata, crate_purposes, release=None, musl=False):
    packages = {
        (package["name"], package["version"], package["source"]): package
        for package in metadata["packages"]
    }
    rows = []
    for key in sorted(kept, key=str):
        name, version, _ = key
        label = f"{name} {version}"
        package = packages.get(key)
        if package is None:
            raise ValueError(f"{label}: locked, but missing from the Cargo metadata")
        purpose = crate_purposes.get(name)
        if not isinstance(purpose, str) or not purpose.strip():
            raise ValueError(f"{label}: {purposes.LABEL} states no purpose for it")
        rows.append(
            Component(
                name,
                version,
                notices.relied_on(package, metadata),
                crate_source(package),
                purpose.strip(),
            )
        )
        for vendored in VENDORED:
            if vendored.crate == name:
                upstream, source = vendored.provenance(package)
                rows.append(
                    Component(
                        vendored.name,
                        upstream,
                        vendored.license,
                        source,
                        vendored.purpose,
                    )
                )
    if release is not None:
        rows.append(standard_library(release))
    if musl:
        if release is None:
            raise ValueError("musl is linked only by packages of the pinned toolchain")
        rows.append(musl_library(release))
    seen = set()
    for row in rows:
        if (row.name, row.version) in seen:
            raise ValueError(f"{row.name} {row.version}: listed twice")
        seen.add((row.name, row.version))
    return sorted(
        rows, key=lambda row: (row.name.casefold(), notices.version_key(row.version))
    )


def row_line(row):
    fields = (row.name, row.version, row.license, row.source, row.purpose)
    for column, field in zip(COLUMNS, fields):
        if not field or re.search(r"[\t\r\n]", field):
            raise ValueError(
                f"{row.name} {row.version}: the {column} must be one line "
                "of text, without tabs"
            )
    return "\t".join(fields)


def render(rows):
    text = "\n".join(["\t".join(COLUMNS), *map(row_line, rows)]) + "\n"
    return notices.refuse_gnu(text, f"the {NAME} rows")


def generate(hosts, metadata):
    crate_purposes = purposes.read()
    pinned = toolchain.channel()
    inventories = {}
    with tempfile.TemporaryDirectory(prefix="yamaa-component-inventory-") as scratch:
        for host in hosts:
            kept = engine_bundle.stage_workspace(host, Path(scratch) / host)
            release = pinned if host in BINARY_HOSTS else None
            musl = host in MUSL_HOSTS
            inventories[host] = render(
                components(kept, metadata, crate_purposes, release, musl)
            )
    return inventories


def source_inventory(text):
    lines = text.splitlines(keepends=True)
    rows = [line for line in lines if line.partition("\t")[0] != STANDARD_LIBRARY]
    if len(lines) - len(rows) != 1:
        raise ValueError(
            f"python/{NAME}: the wheels' inventory must hold one {STANDARD_LIBRARY} "
            "row, which the Python source archive leaves out"
        )
    return "".join(rows)


def installed_inventory(text, release):
    if any(line.partition("\t")[0] == STANDARD_LIBRARY for line in text.splitlines()):
        raise ValueError(
            f"R/yamaa/inst/{NAME}: the R source package's inventory must hold no "
            f"{STANDARD_LIBRARY} row, which configure appends at installation"
        )
    return text + row_line(standard_library(release, INSTALLED_PURPOSE)) + "\n"


def committed():
    return {host: directory / NAME for host, directory in notices.copies().items()}


def listed(text):
    return {
        tuple(line.split("\t")[:2]) for line in text.splitlines()[1:] if "\t" in line
    }


def malformed(text):
    """The numbers of an inventory's lines that do not hold one field for each
    column, such as a conflict marker that a merge left behind."""
    return [
        number
        for number, line in enumerate(text.splitlines(), start=1)
        if line.count("\t") != len(COLUMNS) - 1
    ]


def check(generated, paths, project):
    errors = []
    if NAME not in project.get("license-files", ()):
        errors.append(
            f"python/pyproject.toml: license-files must list {NAME}, so that the "
            "Python packages carry it"
        )
    for host, path in paths.items():
        relative = path.relative_to(notices.ROOT).as_posix()
        if not path.is_file():
            errors.append(f"{relative}: missing")
            continue
        expected = generated[host]
        if not stale({path: expected.encode("utf-8")}):
            continue
        text = path.read_bytes().decode("utf-8")
        for number in malformed(text):
            errors.append(
                f"{relative}:{number}: not a row of {len(COLUMNS)} tab-separated fields"
            )
        for name, version in sorted(listed(expected) - listed(text)):
            errors.append(
                f"{relative}: no row for {name} {version}, which the {host} "
                "bundle ships"
            )
        for name, version in sorted(listed(text) - listed(expected)):
            errors.append(
                f"{relative}: lists {name} {version}, which the {host} bundle no "
                "longer ships"
            )
        errors.append(
            f"{relative}: differs from the inventory that the {host} bundle's "
            f"trimmed lock, {purposes.LABEL} and the vendored sources give"
        )
    return errors


def linked_crates(text, metadata):
    members = set(metadata["workspace_members"])
    third_party = {
        (package["name"], package["version"])
        for package in metadata["packages"]
        if package["id"] not in members
    }
    linked = set()
    for line in text.splitlines()[1:]:
        name, version, _, _, purpose = line.split("\t")
        if (name, version) in third_party and not purpose.startswith(UNLINKED):
            linked.add((name, version))
    return linked


def notice_problems(generated, metadata):
    """Messages for each host whose LICENSE-THIRD-PARTY.txt lists other crates
    than its inventory marks as linked (#3470).

    An inventory states one purpose for each crate name, whatever the releases
    of that name that it lists, so the notices must list a release of each
    name that it marks as linked, and each release that they list must be a
    row that it marks as linked. A missing notice is
    generate_third_party_notices's to report.
    """
    errors = []
    for host, directory in notices.copies().items():
        path = directory / notices.NOTICES
        if not path.is_file():
            continue
        relative = path.relative_to(notices.ROOT).as_posix()
        inventory = (directory / NAME).relative_to(notices.ROOT).as_posix()
        listed = notices.committed_entries(path.read_bytes().decode("utf-8"))
        linked = linked_crates(generated[host], metadata)
        named = {name for name, _ in listed}
        for name, version in sorted(listed - linked):
            errors.append(
                f"{relative}: lists {name} {version}, which {inventory} does not "
                "mark as linked"
            )
        for name, version in sorted(linked):
            if name not in named:
                errors.append(
                    f"{relative}: no entry for {name} {version}, which {inventory} "
                    "marks as linked"
                )
    return errors


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument(
        "--write", action="store_true", help="regenerate the committed inventories"
    )
    actions.add_argument(
        "--host",
        choices=sorted(engine_bundle.BINDINGS),
        help="write this host's inventory to standard output instead",
    )
    args = parser.parse_args(argv)
    errors, unlisted = [], []
    try:
        metadata = notices.locked_metadata()
        if args.host:
            inventory = generate([args.host], metadata)[args.host]
            sys.stdout.buffer.write(inventory.encode("utf-8"))
            return
        paths = committed()
        generated = generate(paths, metadata)
        if args.write:
            store(
                {path: generated[host].encode("utf-8") for host, path in paths.items()}
            )
        else:
            errors = check(generated, paths, notices.python_project())
            unlisted = notice_problems(generated, metadata)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")
    if errors or unlisted:
        hints = []
        if errors:
            hints.append(
                "Run: python -m tools.packaging.generate_component_inventory --write"
            )
        if unlisted:
            hints.append(NOTICE_HINT)
        parser.exit(1, "\n".join(errors + unlisted + hints) + "\n")
    for host, path in paths.items():
        count = len(listed(generated[host]))
        print(
            f"{'Wrote ' if args.write else ''}"
            f"{path.relative_to(notices.ROOT).as_posix()}: the {count} components "
            f"of the {host} bundle"
        )


if __name__ == "__main__":
    main()

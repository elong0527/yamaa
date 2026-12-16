"""Stage the crates that crates.io receives, and package them as it would.

crates.io receives six crates (#5522): `yamaa`, the facade, which is the
supported Rust interface; the three engine crates it is built from,
yamaa-core, yamaa-adapters and yamaa-application, which keep no interface
from one release to the next and which the facade requires at its own exact
version; yamaa-cli, the command line; and yamaa-saphyr-parser, the vendored
YAML parser, which yamaa-adapters requires by its own name. A crate says in
its manifest that it is published, with `publish = ["crates-io"]`. The host
bindings and the boundary crate they negotiate through are not published.

The crates are packaged from the command line's bundle
(tools/staging/engine_bundle.py), the workspace that its binaries build from,
not from rust/ itself. The bundle holds the selftest cases that the facade
embeds, and no tests, examples or member dev-dependencies, so a published
crate builds from what it holds. This stage adds what a registry package
carries and a bundle does not: in each member the project's LICENSE and the
member's README.md, and in a member licensed under Unicode-3.0 its
unicode/LICENSE.txt, as LICENSE-UNICODE.txt. The command line's crate keeps
the notices of the binaries that are built from it. The vendored crates join
the workspace as members, so that Cargo packages them with the crates that
require them, and each takes the release's version there. In the checkout a
vendored crate keeps the version of the upstream release it is a copy of
while its source takes fixes from one yamaa release to the next; a version
on crates.io is permanent, so the crate is published with every release
under that release's version, like the crates that require it.

    python -m tools.staging.crates_io package <new directory>

writes the staged workspace to <new directory>/rust and runs
`cargo package --workspace --locked` there: Cargo builds each packaged crate
against the others as crates.io would serve them, and leaves the `.crate`
files in <new directory>/target/package. It uploads nothing.

    python -m tools.staging.crates_io check

does the same in a scratch directory without that build, which
`make check-repository` runs: it fails while a manifest does not declare what
crates.io needs, or Cargo cannot package a crate.

    python -m tools.staging.crates_io publish <directory> [options]

runs `cargo publish --workspace --locked` in the workspace that `package`
staged in <directory>, with the options that follow, such as `--dry-run`,
which uploads nothing, or `--exclude <crate>`. It is a release step
(CONTRIBUTING.md, "Releasing") and refuses a release candidate: a version on
crates.io is permanent, so only a final release goes there.
"""

import argparse
import os
import subprocess
import tempfile
import tomllib
from pathlib import Path

from tools.ci.toolchain import channel
from tools.packaging import release_identity
from tools.paths import ROOT, WORKSPACE
from tools.staging import engine_bundle

# The bundle the crates are packaged from: the engine crates and the command
# line, with the vendored crates.
HOST = "cli"
# What a published crate's manifest declares for `publish`.
REGISTRY = ["crates-io"]
# What a published crate declares besides: crates.io refuses a crate without
# a description or a license, and the others are what its page links to.
REQUIRED = ("description", "license", "repository")
MANIFEST = engine_bundle.MANIFEST
LICENSE, README = "LICENSE", "README.md"
# The license of the Unicode data that a crate's tables are generated from,
# where the crate keeps it and under which name its package carries it.
UNICODE = ("Unicode-3.0", "unicode/LICENSE.txt", "LICENSE-UNICODE.txt")
BUNDLE_MEMBERS = 'members = ["crates/*"]\n'
MEMBERS = ["crates/*", "vendor/*"]


def manifests(workspace=WORKSPACE):
    """The workspace's package table, and each crate's directory and package
    table by name, with what a member inherits from the workspace filled in:
    the workspace members first, in manifest order, then the vendored crates."""
    document = tomllib.loads((workspace / MANIFEST).read_text(encoding="utf-8"))
    shared = document["workspace"].get("package", {})
    directories = [
        path
        for member in document["workspace"]["members"]
        for path in sorted(workspace.glob(member))
        if path.is_dir()
    ]
    vendor = workspace / "vendor"
    if vendor.is_dir():
        directories += sorted(
            path
            for path in vendor.iterdir()
            if path.is_dir() and path not in directories
        )
    crates = {}
    for directory in directories:
        package = tomllib.loads((directory / MANIFEST).read_text(encoding="utf-8"))[
            "package"
        ]
        crates[package["name"]] = (
            directory,
            {
                key: shared.get(key) if value == {"workspace": True} else value
                for key, value in package.items()
            },
        )
    return crates


def published(workspace=WORKSPACE):
    """The names of the crates that crates.io receives: the members of the
    command line's bundle and the vendored crates."""
    vendored = [
        name
        for name, (directory, _) in manifests(workspace).items()
        if directory.parent == workspace / "vendor"
    ]
    return (*engine_bundle.members(HOST), *vendored)


def declaration_errors(workspace=WORKSPACE):
    """Every way the manifests disagree with the crates that are published.

    A published crate names crates.io alone as its registry and declares each
    REQUIRED field; a member has a README.md, and a vendored crate the readme
    file its manifest names; a crate licensed under Unicode-3.0 holds that
    license. Every other workspace member declares `publish = false`.
    """
    crates = manifests(workspace)
    names = published(workspace)
    errors = []
    for name in names:
        if name not in crates:
            errors.append(f"{name}: crates.io receives it, but rust/ has no such crate")
    for name, (directory, package) in crates.items():
        label = f"{directory.relative_to(workspace).as_posix()}/{MANIFEST}"
        if name not in names:
            if package.get("publish") is not False:
                errors.append(
                    f"{label}: {name} is not published, so it declares "
                    "`publish = false`, or inherits it from the workspace"
                )
            continue
        if package.get("publish") != REGISTRY:
            errors.append(
                f"{label}: {name} is published, so it declares "
                '`publish = ["crates-io"]`'
            )
        for field in REQUIRED:
            value = package.get(field)
            if not isinstance(value, str) or not value.strip():
                errors.append(f"{label}: {name} is published without a {field}")
        readme = package.get("readme", README)
        if not isinstance(readme, str) or not (directory / readme).is_file():
            errors.append(f"{label}: {name} is published without its {readme}")
        marker, source, _ = UNICODE
        if marker in str(package.get("license")) and not (directory / source).is_file():
            errors.append(
                f"{label}: {name} is licensed under {marker} without {source}"
            )
    return errors


def additions(workspace=WORKSPACE):
    """Yield (path in the staged workspace, checkout file) for each file that
    a member's registry package carries and the bundle does not."""
    crates = manifests(workspace)
    marker, source, staged = UNICODE
    for member in engine_bundle.members(HOST):
        directory, package = crates[member]
        yield f"crates/{member}/{LICENSE}", workspace.parent / LICENSE
        yield f"crates/{member}/{README}", directory / README
        if marker in str(package.get("license")):
            yield f"crates/{member}/{staged}", directory / source


def workspace_manifest(workspace=WORKSPACE):
    """The bundle's workspace manifest with the vendored crates as members.

    The canonical manifest keeps them out of the workspace, so that its test
    and Clippy runs leave upstream sources alone. Here they are packaged with
    the crates that require them, so `vendor/*` joins the members and the
    `exclude` line goes; it must name the vendored crates and nothing else,
    and the result must parse as the bundle's manifest with those two changes.
    """
    text = engine_bundle.workspace_manifest(HOST, workspace)
    expected = tomllib.loads(text)
    vendored = sorted(
        directory.relative_to(workspace).as_posix()
        for directory, _ in manifests(workspace).values()
        if directory.parent == workspace / "vendor"
    )
    excluded = expected["workspace"].pop("exclude", [])
    if sorted(excluded) != vendored:
        raise ValueError(
            "rust/Cargo.toml: the workspace must exclude the vendored crates, "
            f"{vendored}, and nothing else, not {sorted(excluded)}"
        )
    expected["workspace"]["members"] = MEMBERS
    lines = [
        'members = ["crates/*", "vendor/*"]\n' if line == BUNDLE_MEMBERS else line
        for line in text.splitlines(keepends=True)
        if not line.startswith("exclude = ")
    ]
    manifest = "".join(lines)
    try:
        rewritten = tomllib.loads(manifest)
    except tomllib.TOMLDecodeError:
        rewritten = None
    if rewritten != expected:
        raise ValueError(
            "rust/Cargo.toml: write the workspace exclude and members on one line each"
        )
    return manifest


def stage(destination: Path, workspace=WORKSPACE):
    """Write the workspace that crates.io's packages are made from to a new
    directory: the command line's bundle with its verified trimmed lock, the
    additions, and the manifest that makes the vendored crates members."""
    errors = declaration_errors(workspace)
    if errors:
        raise ValueError("\n".join(errors))
    if destination.exists():
        raise FileExistsError(f"{destination} already exists")
    engine_bundle.stage_workspace(HOST, destination, workspace)
    for relative, path in additions(workspace):
        target = destination / relative
        if target.exists():
            raise ValueError(f"{relative}: the bundle already holds this file")
        target.write_bytes(path.read_bytes())
    (destination / MANIFEST).write_bytes(workspace_manifest(workspace).encode("utf-8"))
    release_vendored(destination)


def _replace(path: Path, old: str, new: str, count: int | None = 1):
    """Replace `old` with `new` in a staged file, where it must occur `count`
    times, or at least once when `count` is None. Returns the occurrences."""
    text = path.read_bytes().decode("utf-8")
    found = text.count(old)
    if found == 0 or count not in (None, found):
        raise ValueError(
            f"{path}: `{old.strip()}` occurs {found} times, so the crate's "
            "version cannot be set to the release's"
        )
    path.write_bytes(text.replace(old, new).encode("utf-8"))
    return found


def release_vendored(staged: Path):
    """Give each vendored crate of a staged workspace the release's version:
    in its manifest, in every member's requirement on it, of which there is
    at least one, and in the lock. Cargo, which packages the workspace with
    `--locked`, refuses a rewriting that left the three apart."""
    crates = manifests(staged)
    document = tomllib.loads((staged / MANIFEST).read_text(encoding="utf-8"))
    release = document["workspace"]["package"]["version"]
    members = [
        directory / MANIFEST
        for directory, _ in crates.values()
        if directory.parent != staged / "vendor"
    ]
    for name, (directory, package) in crates.items():
        if directory.parent != staged / "vendor":
            continue
        version = package["version"]
        _replace(
            directory / MANIFEST,
            f'\nversion = "{version}"\n',
            f'\nversion = "{release}"\n',
        )
        requirement = f'\n{name} = {{ version = "={version}", '
        requirements = 0
        for manifest in members:
            if requirement in manifest.read_bytes().decode("utf-8"):
                requirements += _replace(
                    manifest,
                    requirement,
                    f'\n{name} = {{ version = "={release}", ',
                    None,
                )
        if not requirements:
            raise ValueError(
                f"{staged}: no member requires {name} as `{requirement.strip()}`"
            )
        _replace(
            staged / engine_bundle.LOCK,
            f'name = "{name}"\nversion = "{version}"\n',
            f'name = "{name}"\nversion = "{release}"\n',
        )


def crate_files(workspace: Path):
    """The names of the `.crate` files of a staged workspace's crates."""
    return sorted(
        f"{name}-{package['version']}.crate"
        for name, (_, package) in manifests(workspace).items()
    )


def package(destination: Path, verify=True, workspace=WORKSPACE):
    """Stage into `destination`/rust and let Cargo package every crate there,
    building each against the others unless `verify` is false. Returns the
    `.crate` files, which must be exactly the published crates'."""
    staged = destination / "rust"
    stage(staged, workspace)
    target = destination / "target"
    # The staged workspace carries no toolchain file. Packaging a workspace
    # whose crates require one another needs Cargo 1.90, so this runs the
    # pinned toolchain whatever toolchain the caller has active.
    subprocess.run(
        [
            "cargo",
            "package",
            "--workspace",
            "--locked",
            *(() if verify else ("--no-verify",)),
            "--target-dir",
            str(target),
        ],
        cwd=staged,
        env=os.environ | {"RUSTUP_TOOLCHAIN": channel(workspace)},
        check=True,
    )
    files = sorted((target / "package").glob("*.crate"))
    if [path.name for path in files] != crate_files(staged):
        raise ValueError(
            "Cargo packaged "
            + ", ".join(path.name for path in files)
            + ", not the published crates "
            + ", ".join(crate_files(staged))
        )
    return files


def publish(destination: Path, options=(), root=ROOT):
    """Let Cargo publish the crates of the workspace staged in `destination`,
    with `options` after its own. Refuses a release candidate, and a workspace
    that was staged from another release than the one `root` prepares."""
    identity = release_identity.read(root)
    if identity.candidate is not None:
        raise ValueError(
            f"release {identity} is a candidate: a version on crates.io is "
            "permanent, so only a final release is published there"
        )
    staged = destination / "rust"
    document = tomllib.loads((staged / MANIFEST).read_text(encoding="utf-8"))
    version = document["workspace"]["package"]["version"]
    if version != identity.cargo:
        raise ValueError(
            f"{staged} holds the crates of {version}, not of release {identity}; "
            "package them again"
        )
    subprocess.run(
        ["cargo", "publish", "--workspace", "--locked", *options],
        cwd=staged,
        env=os.environ | {"RUSTUP_TOOLCHAIN": channel(root / "rust")},
        check=True,
    )


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    packaging = commands.add_parser(
        "package", help="stage, package and build the crates"
    )
    packaging.add_argument("directory", type=Path)
    commands.add_parser("check", help="stage and package the crates without building")
    publishing = commands.add_parser(
        "publish", help="publish the packaged crates of a final release"
    )
    publishing.add_argument("directory", type=Path)
    publishing.add_argument(
        "options",
        nargs=argparse.REMAINDER,
        help="options for cargo publish, such as --dry-run",
    )
    arguments = parser.parse_args(argv)
    try:
        if arguments.command == "package":
            files = package(arguments.directory.resolve())
            for path in files:
                print(path)
        elif arguments.command == "publish":
            publish(arguments.directory.resolve(), arguments.options)
        else:
            with tempfile.TemporaryDirectory(prefix="yamaa-crates-io-") as scratch:
                files = package(Path(scratch) / "crates", verify=False)
            print(
                f"tools/staging/crates_io.py: Cargo packages the {len(files)} "
                "crates that crates.io receives"
            )
    except ValueError as error:
        raise SystemExit(str(error)) from error


if __name__ == "__main__":
    main()

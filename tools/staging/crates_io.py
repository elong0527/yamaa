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
(tools/staging/engine_bundle.py), a standalone workspace of exactly these
crates, not from rust/ itself. The bundle holds the selftest cases that the
facade embeds, and no tests, examples or member dev-dependencies, so a
published crate builds from what it holds. This stage adds what a registry
package carries and a bundle does not: in each member the project's LICENSE
and the member's README.md, and in a member licensed under Unicode-3.0 its
unicode/LICENSE.txt, at that path, where its sources point, and in the
facade the example that its documentation names. The command line's crate
keeps the notices that its binary archives carry. The vendored
crates join the workspace as members, so that Cargo packages them with the
crates that require them, and each takes the release's version there. In the
checkout a vendored crate keeps the version of the upstream release it is a
copy of while its source takes fixes from one yamaa release to the next; a
version on crates.io is permanent, so the crate is published with every
release under that release's version, like the crates that require it.

    python -m tools.staging.crates_io package <new directory>

writes the staged workspace to <new directory>/rust and runs
`cargo package --workspace --locked` there: Cargo builds each packaged crate
against the others as crates.io would serve them, and leaves the `.crate`
files in <new directory>/target/package. It then builds the documentation of
every staged crate, marked as docs.rs marks its builds, and refuses a link
in the facade's that rustdoc cannot resolve: docs.rs documents a crate once
it is uploaded, and a version cannot be uploaded again. It uploads nothing.
The directory lies outside every git checkout: inside one, Cargo reads that
repository's status and ignore rules for the staged files.

    python -m tools.staging.crates_io check

does the same in a scratch directory without that build, which
`make check-repository` runs: it fails while a manifest does not declare what
crates.io needs, or Cargo cannot package a crate.

    python -m tools.staging.crates_io publish [--dry-run] [--no-verify]
        [--exclude <crate>]...

stages the same workspace in a scratch directory and runs
`cargo publish --workspace --locked` there, without each crate that
`--exclude` names, which the registry already holds. With `--dry-run` Cargo
uploads nothing, so it rehearses on any tree, and `--no-verify` skips its
builds. Without it the upload is a release step (CONTRIBUTING.md,
"Releasing"), and a version on crates.io is permanent, so it is made only
from the release itself: a final release, from a clean checkout of the
commit that its tag names, of files that commit holds. The command takes no
other Cargo option, so Cargo uploads the workspace that was staged and
nothing else.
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
# and where the crate keeps it, which is where its package carries it: the
# generated tables and the manifests name that path.
UNICODE = ("Unicode-3.0", "unicode/LICENSE.txt")
# The crate that is the supported Rust interface, whose documentation is the
# one a user reads.
FACADE = "yamaa"
# The examples that a member's documentation names, which its package carries
# so that the documentation holds there too: the bundle holds none.
EXAMPLES = {FACADE: ("examples/memory.rs",)}
# How docs.rs marks a build of documentation: the variable that build scripts
# see, and the cfg of the crate being documented.
DOCS_RS = {"DOCS_RS": "1", "RUSTDOCFLAGS": "--cfg docsrs"}
# After an upload that stopped part way, Cargo resolves the crates still to
# upload against the ones that arrived, which are minutes old: the dependency
# cooldown (.cargo/config.toml), wherever Cargo reads it, would refuse them.
PUBLISH_AGE = "CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE"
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
    license, and a member each of its EXAMPLES. Every other workspace member
    declares `publish = false`.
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
        marker, source = UNICODE
        if marker in str(package.get("license")) and not (directory / source).is_file():
            errors.append(
                f"{label}: {name} is licensed under {marker} without {source}"
            )
        for example in EXAMPLES.get(name, ()):
            if not (directory / example).is_file():
                errors.append(f"{label}: {name} is published without its {example}")
    return errors


def additions(workspace=WORKSPACE):
    """Yield (path in the staged workspace, checkout file) for each file that
    a member's registry package carries and the bundle does not."""
    crates = manifests(workspace)
    marker, source = UNICODE
    for member in engine_bundle.members(HOST):
        directory, package = crates[member]
        yield f"crates/{member}/{LICENSE}", workspace.parent / LICENSE
        yield f"crates/{member}/{README}", directory / README
        if marker in str(package.get("license")):
            yield f"crates/{member}/{source}", directory / source
        for example in EXAMPLES.get(member, ()):
            yield f"crates/{member}/{example}", directory / example


def staged_files(workspace=WORKSPACE):
    """The checkout files that the stage copies: the bundle's sources and the
    additions."""
    return [
        path
        for _, path in (*engine_bundle.sources(HOST, workspace), *additions(workspace))
    ]


def outside_checkouts(destination: Path):
    """Refuse a directory inside a git checkout for the staged workspace.

    Cargo looks for a repository above the workspace it packages. Inside one
    it takes the staged files for uncommitted changes of that repository,
    which it refuses, and reads its ignore rules for them, which could keep a
    staged file out of a package.
    """
    existing = destination
    while not existing.is_dir():
        existing = existing.parent
    top = _git(existing, "rev-parse", "--show-toplevel")
    if top is not None:
        raise ValueError(
            f"{destination} is inside the git checkout {top}: stage the crates "
            "in a directory outside every checkout"
        )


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
        target.parent.mkdir(parents=True, exist_ok=True)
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


def document(staged: Path, target: Path, workspace=WORKSPACE):
    """Build the documentation of every crate staged at `staged`, marked as
    docs.rs marks its builds, then the facade's with an unresolved link
    refused.

    The engine crates behind the facade keep no interface, so a link that
    does not resolve in theirs stays a warning.
    """
    environment = os.environ | {"RUSTUP_TOOLCHAIN": channel(workspace)} | DOCS_RS
    shared = ["--locked", "--target-dir", str(target)]
    for command in (
        ["cargo", "doc", "--workspace", "--no-deps", *shared],
        [
            "cargo",
            "rustdoc",
            "--package",
            FACADE,
            "--lib",
            *shared,
            "--",
            "--deny",
            "rustdoc::broken_intra_doc_links",
        ],
    ):
        subprocess.run(command, cwd=staged, env=environment, check=True)


def package(destination: Path, verify=True, workspace=WORKSPACE):
    """Stage into `destination`/rust and let Cargo package every crate there.
    Unless `verify` is false, Cargo builds each against the others, and the
    documentation of each is built too. Returns the `.crate` files, which
    must be exactly the published crates'."""
    outside_checkouts(destination)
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
    if verify:
        document(staged, target, workspace)
    return files


def _git(root: Path, *arguments):
    """What `git` prints for `arguments` in the checkout at `root`, or None
    when it fails."""
    done = subprocess.run(
        ["git", "-C", str(root), *arguments],
        capture_output=True,
        text=True,
        check=False,
    )
    return done.stdout.strip() if done.returncode == 0 else None


def upload_errors(root=ROOT):
    """Every reason the checkout at `root` is not a release to upload.

    A version on crates.io is permanent, and the release's version stays in
    the tree from one release until the next is prepared, so the version
    alone does not say that a tree is the release. The release is the commit
    that its tag names: a candidate has no place on crates.io, and any other
    commit, or a tree with changes, holds other sources under that version.
    """
    identity = release_identity.read(root)
    if identity.candidate is not None:
        return [
            f"release {identity} is a candidate: a version on crates.io is "
            "permanent, so only a final release is published there"
        ]
    errors = []
    head = _git(root, "rev-parse", "--verify", "--quiet", "HEAD^{commit}")
    tagged = _git(
        root, "rev-parse", "--verify", "--quiet", f"refs/tags/{identity.tag}^{{commit}}"
    )
    if head is None:
        errors.append(f"{root} is not a git checkout with a commit")
    elif tagged is None:
        errors.append(
            f"tag {identity.tag} is not in this checkout: the crates of release "
            f"{identity} are published from the commit that its tag names"
        )
    elif head != tagged:
        errors.append(
            f"the checkout is at {head}, not at {tagged}, the commit of tag "
            f"{identity.tag}: the crates of release {identity} are published "
            "from that commit"
        )
    if head is not None and _git(root, "status", "--porcelain") != "":
        errors.append(
            "the checkout holds changes or untracked files: the crates of a "
            "release are published from its commit as it is"
        )
    if head is not None and not errors:
        # git's status leaves out an ignored file, which the stage would
        # copy all the same, from a vendored crate's directory for one.
        tracked = set((_git(root, "ls-files", "-z") or "").split("\0"))
        for path in staged_files(root / "rust"):
            relative = path.relative_to(root).as_posix()
            if relative not in tracked:
                errors.append(
                    f"{relative}: the stage copies this file, which the commit "
                    f"of tag {identity.tag} does not hold"
                )
    return errors


def publish(exclude=(), dry_run=False, verify=True, root=ROOT):
    """Stage the crates of the checkout at `root` in a scratch directory and
    let Cargo publish them, without the published crates that `exclude`
    names. A dry run uploads nothing and takes any tree; an upload takes
    only the release itself, and always builds each crate from its package.
    Cargo gets no option that could name another workspace."""
    workspace = root / "rust"
    errors = [] if dry_run else upload_errors(root)
    if not dry_run and not verify:
        errors.append("an upload builds each crate from its package: verify it")
    unknown = sorted(set(exclude) - set(published(workspace)))
    if unknown:
        errors.append(
            ", ".join(unknown) + ": not a crate that crates.io receives, so "
            "it cannot be excluded"
        )
    if errors:
        raise ValueError("\n".join(errors))
    with tempfile.TemporaryDirectory(prefix="yamaa-crates-io-") as scratch:
        outside_checkouts(Path(scratch))
        staged = Path(scratch) / "rust"
        stage(staged, workspace)
        subprocess.run(
            [
                "cargo",
                "publish",
                "--workspace",
                "--locked",
                *(("--dry-run",) if dry_run else ()),
                *(() if verify else ("--no-verify",)),
                *(option for name in exclude for option in ("--exclude", name)),
            ],
            cwd=staged,
            env=os.environ
            | {"RUSTUP_TOOLCHAIN": channel(workspace), PUBLISH_AGE: "allow"},
            check=True,
        )


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    packaging = commands.add_parser(
        "package", help="stage, package, build and document the crates"
    )
    packaging.add_argument("directory", type=Path)
    commands.add_parser("check", help="stage and package the crates without building")
    publishing = commands.add_parser(
        "publish", help="publish the crates of a final release from its tagged commit"
    )
    publishing.add_argument(
        "--dry-run", action="store_true", help="rehearse on any tree: upload nothing"
    )
    publishing.add_argument(
        "--no-verify",
        action="store_true",
        help="with --dry-run, skip building each crate from its package",
    )
    publishing.add_argument(
        "--exclude",
        action="append",
        default=[],
        metavar="CRATE",
        help="a crate the registry already holds, after an upload that stopped",
    )
    arguments = parser.parse_args(argv)
    try:
        if arguments.command == "package":
            files = package(arguments.directory.resolve())
            for path in files:
                print(path)
        elif arguments.command == "publish":
            publish(arguments.exclude, arguments.dry_run, not arguments.no_verify)
        else:
            with tempfile.TemporaryDirectory(prefix="yamaa-crates-io-") as scratch:
                files = package(Path(scratch) / "crates", verify=False)
            print(
                f"tools/staging/crates_io.py: Cargo packages the {len(files)} "
                "crates that crates.io receives"
            )
    except (ValueError, FileExistsError) as error:
        raise SystemExit(str(error)) from error
    except subprocess.CalledProcessError as error:
        # Cargo has said why on its own standard error.
        raise SystemExit(error.returncode) from error


if __name__ == "__main__":
    main()

"""The one identity of the release a tree prepares, and its spellings.

`tools/packaging/release.toml` writes the identity once: the final release
version X.Y.Z and, for a release candidate, its number N. Each package format
spells that identity in its own syntax (#3030 D53):

| Release | Python | Cargo | R | Tag |
| --- | --- | --- | --- | --- |
| Final | X.Y.Z | X.Y.Z | X.Y.Z | yamaa-vX.Y.Z |
| Candidate N | X.Y.ZrcN | X.Y.Z-rc.N | X.Y.Z | yamaa-vX.Y.Z-rc.N |

An R version holds digits and separators only, so the R package keeps the
final version through the candidates. A candidate lives in the tag, the Python
and Cargo versions and the release body.
"""

import re
import subprocess
import tomllib
from dataclasses import dataclass

from tools.paths import ROOT

DECLARATION = "tools/packaging/release.toml"
VERSION = r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)"
TAG = re.compile(rf"yamaa-v({VERSION})(?:-rc\.([1-9][0-9]*))?")
TAG_FORMS = "yamaa-vX.Y.Z or yamaa-vX.Y.Z-rc.N"


@dataclass(frozen=True)
class Identity:
    version: str
    candidate: int | None = None

    def __post_init__(self):
        if not isinstance(self.version, str) or not re.fullmatch(VERSION, self.version):
            raise ValueError(f"the release version must be X.Y.Z, not {self.version!r}")
        if self.candidate is not None and (
            type(self.candidate) is not int or self.candidate < 1
        ):
            raise ValueError(
                "the release candidate must be a positive integer, not "
                f"{self.candidate!r}"
            )

    @property
    def python(self):
        if self.candidate is None:
            return self.version
        return f"{self.version}rc{self.candidate}"

    @property
    def cargo(self):
        if self.candidate is None:
            return self.version
        return f"{self.version}-rc.{self.candidate}"

    @property
    def r(self):
        return self.version

    @property
    def tag(self):
        return f"yamaa-v{self.cargo}"

    def previous(self):
        if self.candidate is None or self.candidate == 1:
            return None
        return Identity(self.version, self.candidate - 1)

    def __str__(self):
        if self.candidate is None:
            return self.version
        return f"{self.version} release candidate {self.candidate}"


def from_tag(tag):
    match = TAG.fullmatch(tag) if isinstance(tag, str) else None
    if match is None:
        raise ValueError(f"{tag!r} is not a release tag: {TAG_FORMS}")
    return Identity(match[1], None if match[2] is None else int(match[2]))


def read(root=ROOT):
    try:
        document = tomllib.loads((root / DECLARATION).read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise ValueError(
            f"{DECLARATION}: unreadable release identity: {error}"
        ) from None
    if "version" not in document or set(document) - {"version", "candidate"}:
        raise ValueError(
            f"{DECLARATION}: declare `version` and an optional `candidate`, "
            "and nothing else"
        )
    try:
        return Identity(document["version"], document.get("candidate"))
    except ValueError as error:
        raise ValueError(f"{DECLARATION}: {error}") from None


def query(root, *arguments):
    """What a git command prints in `root`, stripped, or None where it fails."""
    done = subprocess.run(
        ["git", "-C", str(root), *arguments],
        capture_output=True,
        text=True,
        check=False,
    )
    return done.stdout.strip() if done.returncode == 0 else None


def checkout_errors(what, root=ROOT):
    """Every reason the checkout at `root` is not the release it declares,
    which `what`, such as "the crates", is published from.

    The release's version stays in the tree from one release until the next is
    prepared, so the version alone does not say that a tree is the release.
    The release is the commit that its tag names: any other commit, or a tree
    with changes, holds other sources under that version.
    """
    identity = read(root)
    head = query(root, "rev-parse", "--verify", "--quiet", "HEAD^{commit}")
    if head is None:
        return [f"{root} is not a git checkout with a commit"]
    errors = []
    tagged = query(
        root, "rev-parse", "--verify", "--quiet", f"refs/tags/{identity.tag}^{{commit}}"
    )
    if tagged is None:
        errors.append(
            f"tag {identity.tag} is not in this checkout: {what} of release "
            f"{identity} are published from the commit that its tag names"
        )
    elif head != tagged:
        errors.append(
            f"the checkout is at {head}, not at {tagged}, the commit of tag "
            f"{identity.tag}: {what} of release {identity} are published "
            "from that commit"
        )
    if query(root, "status", "--porcelain") != "":
        errors.append(
            f"the checkout holds changes or untracked files: {what} of a "
            "release are published from its commit as it is"
        )
    return errors

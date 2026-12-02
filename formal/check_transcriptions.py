"""Check that the Rust each Lean model transcribes is still the Rust it reads.

A Lean docstring that names one file under `rust/crates/` and quotes
```rust blocks says those blocks are the code its definition models. Each
block, whitespace aside, must still occur in that file. When the Rust
changes, this check fails until the model is read against the new code and
its quotation updated, so a proof never silently describes code that is
gone.

Run from the repository root: `python3 formal/check_transcriptions.py`.
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOCSTRING = re.compile(r"/--(.*?)-/", re.S)
SOURCE = re.compile(r"`(rust/crates/[^`]+\.rs)`")
BLOCK = re.compile(r"```rust\n(.*?)```", re.S)


def words(text):
    """The text with every run of whitespace made one space."""
    return " ".join(text.split())


def check(root=ROOT):
    """Return the failures and the number of quoted blocks checked."""
    failures = []
    checked = 0
    for lean in sorted((root / "formal" / "Formal").rglob("*.lean")):
        relative = lean.relative_to(root)
        for docstring in DOCSTRING.findall(lean.read_text(encoding="utf-8")):
            blocks = BLOCK.findall(docstring)
            if not blocks:
                continue
            sources = sorted(set(SOURCE.findall(docstring)))
            if len(sources) != 1:
                failures.append(
                    f"{relative}: a docstring quoting Rust names {len(sources)} "
                    "source files; name exactly one"
                )
                continue
            source = root / sources[0]
            if not source.is_file():
                failures.append(f"{relative}: {sources[0]} does not exist")
                continue
            text = words(source.read_text(encoding="utf-8"))
            for block in blocks:
                checked += 1
                if words(block) not in text:
                    first = block.strip().splitlines()[0]
                    failures.append(
                        f"{relative}: the block starting `{first}` is no longer "
                        f"in {sources[0]}; read the model against the new code"
                    )
    if not checked:
        failures.append("no quoted Rust block was found under formal/Formal")
    return failures, checked


def main():
    failures, checked = check()
    for failure in failures:
        print(f"ERROR: {failure}", file=sys.stderr)
    if failures:
        return 1
    print(f"{checked} quoted Rust blocks match their sources")
    return 0


if __name__ == "__main__":
    sys.exit(main())

"""The source manifests of the interface stability check (#3030 P-STAB-1).

These manifests are read from the sources themselves in both trees, not from
a committed inventory.

- `rust/crates/yamaa-core/src/diagnostic/mod.rs`, the core registry: the
  (phase, condition, rule) triple of each cause. A removed triple breaks: an
  existing failure would report another condition or rule. Cause names are
  not compared. A rule is the ID the cause cites, whichever rule files define
  it, so that 0.5.0's requirement IDs compare too. The registry must be in
  both trees, so when it moves the check fails naming its path, and the pull
  request that moves it adds the new path to REGISTRIES.
- `rules`: the ID of each rule card in `rules/**/*.md`. A removed card
  breaks, because numbers are never reused. A card may move to another rule
  file.

The benchmarks of a release are not compared here, file by file: later edits
of them are maintenance. `tools/conformance/released.py` instead runs the
newest release's benchmarks on the current engine and requires the results
they expect.
"""

import re

from tools.rules.model import load, load_ref
from tools.validation.check_diagnostics import cause_pattern, registry_lines
from tools.validation.interface_manifests import Change, ManifestError

# The core registry's path, newest first: a pull request that moves the
# registry adds its new path, and the older tags keep the old one.
REGISTRIES = ("rust/crates/yamaa-core/src/diagnostic/mod.rs",)
# A cause's rule as any release spells it.
CAUSE = cause_pattern(re.compile(r"[A-Z]+-[0-9]+"))
RULES = "rules"


def compare(baseline, current):
    return [
        *_compare_identities(baseline, current),
        *_compare_cards(baseline, current),
    ]


def identities(tree):
    for path in REGISTRIES:
        text = tree.text(path)
        if text is not None:
            break
    else:
        raise ManifestError(
            f"{' or '.join(REGISTRIES)}: the core diagnostic registry is "
            f"missing from {tree}; the pull request that moves it adds its new "
            "path to REGISTRIES in tools/validation/interface_sources.py"
        )
    lines = registry_lines(text)
    if not lines:
        raise ManifestError(f"{path} at {tree}: no cause in a `conditions!` block")
    triples = {}
    for line in lines:
        cause = CAUSE.fullmatch(line)
        if cause is None:
            raise ManifestError(f"{path} at {tree}: unrecognized cause: {line.strip()}")
        _, phase, condition, rule = cause.groups()
        cited = None if rule == "None" else rule[len('Some("') : -len('")')]
        triples.setdefault((phase, condition, cited))
    return path, list(triples)


def _triple(phase, condition, rule):
    return f"({phase}, {condition}, {'null' if rule is None else rule})"


def _compare_identities(baseline, current):
    _, before = identities(baseline)
    path, after = identities(current)
    kept, known = set(after), set(before)
    for triple in before:
        if triple not in kept:
            yield Change(path, _triple(*triple), "removed", breaking=True)
    for triple in after:
        if triple not in known:
            yield Change(path, _triple(*triple), "added", breaking=False)


def rule_cards(tree):
    try:
        rules = load(tree.root) if tree.ref is None else load_ref(tree.root, tree.ref)
    except (OSError, ValueError) as error:
        raise ManifestError(f"{RULES} at {tree}: {error}") from None
    return rules.cards


def _compare_cards(baseline, current):
    before, after = rule_cards(baseline), rule_cards(current)
    if not after:
        raise ManifestError(f"{RULES}: no rule card in {current}")
    for identifier in before:
        if identifier not in after:
            yield Change(RULES, identifier, "removed", breaking=True)
    for identifier in after:
        if identifier not in before:
            yield Change(RULES, identifier, "added", breaking=False)

"""The source manifests of the interface stability check (#3030 P-STAB-1): the
core registry's diagnostic identities and the rule card IDs, against release
tags in temporary repositories. Nothing here reads the network or this
repository's tags."""

import contextlib
import io
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import yaml
from tools.git import Tree
from tools.tests import support
from tools.validation import check_interface_stability as STABILITY
from tools.validation import interface_sources as SOURCES
from tools.validation.interface_manifests import ManifestError

REGISTRY = SOURCES.REGISTRIES[0]
SOURCE = """\
macro_rules! conditions {
    ($($code:ident => ($phase:literal, $condition:literal, $rule:expr),)*) => {};
}

conditions! {
    AlphaFailed => ("validation", "alpha_failed", Some("CT-1")),
    AlphaRetired => ("validation", "alpha_failed", Some("CT-2")),
    // A comment is no cause.
    BetaFailed => ("derivation", "beta_failed", Some("CT-2")),

    InternalError => ("execution", "internal_error", None),
}
"""
CARDS = """\
# Controlled terminology

### CT-1. A value is in its codelist

### CT-2. A codelist lists each value once
"""
TAG = "yamaa-v1.0.0"


class Repository(support.Repository):
    def __init__(self, root):
        super().__init__(root)
        self.write(REGISTRY, SOURCE)
        self.write("rules/terms.md", CARDS)
        self.write(STABILITY.EXCEPTIONS, "exceptions: []\n")

    def tag(self, name=TAG):
        super().tag(name)

    def changes(self, compare, tag=TAG):
        return [
            (change.manifest, change.element, change.what, change.breaking)
            for change in compare(Tree(self.root, tag), Tree(self.root))
        ]

    def check(self):
        output = io.StringIO()
        with (
            mock.patch.object(STABILITY, "COMPARERS", (SOURCES.__name__,)),
            contextlib.redirect_stdout(output),
        ):
            status = STABILITY.main(["--root", str(self.root)])
        return status, output.getvalue()


compare_identities = SOURCES._compare_identities
compare_cards = SOURCES._compare_cards


class Temporary(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.repo = Repository(Path(directory.name) / "repo")


class Identities(Temporary):
    def test_a_removed_triple_breaks_and_a_renamed_cause_does_not(self):
        self.repo.tag()
        self.assertEqual(self.repo.changes(compare_identities), [])
        self.repo.edit(REGISTRY, "AlphaFailed =>", "AlphaRejected =>")
        # Another cause still maps to (execution, internal_error, null).
        self.repo.edit(
            REGISTRY,
            'AlphaRetired => ("validation", "alpha_failed", Some("CT-2"))',
            'InternalPanic => ("execution", "internal_error", None)',
        )
        self.repo.edit(REGISTRY, '"beta_failed", Some("CT-2")', '"beta_failed", None')
        self.repo.edit(
            REGISTRY,
            "    InternalError =>",
            '    GammaFailed => ("verification", "gamma_failed", Some("CT-2")),\n'
            "    InternalError =>",
        )
        self.assertEqual(
            self.repo.changes(compare_identities),
            [
                (REGISTRY, "(validation, alpha_failed, CT-2)", "removed", True),
                (REGISTRY, "(derivation, beta_failed, CT-2)", "removed", True),
                (REGISTRY, "(derivation, beta_failed, null)", "added", False),
                (REGISTRY, "(verification, gamma_failed, CT-2)", "added", False),
            ],
        )

    def test_a_rule_is_the_id_the_cause_cites(self):
        # A historical identifier need not name a card in the current tree.
        self.repo.edit(REGISTRY, 'Some("CT-1")', 'Some("LEGACY-0694")')
        self.repo.tag("yamaa-v0.5.0")
        self.repo.edit(REGISTRY, 'Some("LEGACY-0694")', 'Some("CT-1")')
        self.assertEqual(
            self.repo.changes(SOURCES.compare, "yamaa-v0.5.0"),
            [
                (REGISTRY, "(validation, alpha_failed, LEGACY-0694)", "removed", True),
                (REGISTRY, "(validation, alpha_failed, CT-1)", "added", False),
            ],
        )

    def test_the_registry_must_be_in_both_trees(self):
        self.repo.tag()
        self.repo.remove(REGISTRY)
        message = (
            f"{REGISTRY}: the core diagnostic registry is missing from the "
            "working tree; the pull request that moves it adds its new path to "
            "REGISTRIES in tools/validation/interface_sources.py"
        )
        with self.assertRaises(ManifestError) as raised:
            self.repo.changes(compare_identities)
        self.assertEqual(str(raised.exception), message)
        self.repo.release("1.0.1")
        self.assertEqual(self.repo.check(), (1, f"ERROR: {message}\n"))
        # A tag without the registry fails too.
        self.repo.tag("yamaa-v1.0.1")
        self.repo.write(REGISTRY, SOURCE)
        with self.assertRaisesRegex(ManifestError, " missing from yamaa-v1.0.1;"):
            self.repo.changes(compare_identities, "yamaa-v1.0.1")

    def test_a_malformed_registry_fails(self):
        self.repo.tag()
        for source, message in (
            ("pub enum ConditionCode {}\n", "no cause in a `conditions!` block"),
            ("conditions! {\n}\n", "no cause in a `conditions!` block"),
            (
                'conditions! {\n    Alpha => ("validation", "alpha", Some("ct-1")),\n}\n',
                'unrecognized cause: Alpha => .*Some\\("ct-1"\\)',
            ),
            (
                'conditions! {\n    Alpha => ("validation", "alpha"),\n}\n',
                'unrecognized cause: Alpha => \\("validation", "alpha"\\),$',
            ),
        ):
            with self.subTest(source=source):
                self.repo.write(REGISTRY, source)
                with self.assertRaisesRegex(
                    ManifestError, f"^{REGISTRY} at the working tree: {message}"
                ):
                    self.repo.changes(compare_identities)


class Cards(Temporary):
    def test_a_removed_card_breaks_and_a_moved_card_does_not(self):
        self.repo.tag()
        self.repo.write("rules/terms.md", "# Terms\n\n### CT-1. Retitled\n")
        self.repo.write("rules/lists.md", "# Lists\n\n### CT-3. A new card\n")
        self.assertEqual(
            self.repo.changes(compare_cards),
            [("rules", "CT-2", "removed", True), ("rules", "CT-3", "added", False)],
        )
        self.repo.write("rules/terms.md", "# Terms\n\n### CT-2. Moved\n")
        self.repo.write("rules/lists.md", "# Lists\n\n### CT-1. Moved too\n")
        self.assertEqual(self.repo.changes(compare_cards), [])

    def test_a_working_tree_without_rule_cards_fails(self):
        self.repo.tag()
        self.repo.remove("rules/terms.md")
        with self.assertRaisesRegex(
            ManifestError, "^rules: no rule card in the working tree$"
        ):
            self.repo.changes(compare_cards)


class Check(Temporary):
    def test_the_comparer_is_registered(self):
        self.assertIn(SOURCES.__name__, STABILITY.COMPARERS)

    def test_a_new_major_lists_the_source_breaks_and_passes(self):
        self.repo.tag("yamaa-v0.5.0")
        # The 1.0 rewrite retires a cause and a card.
        self.repo.edit(REGISTRY, '"beta_failed", Some("CT-2")', '"beta_failed", None')
        self.repo.edit(
            REGISTRY,
            '    AlphaRetired => ("validation", "alpha_failed", Some("CT-2")),\n',
            "",
        )
        self.repo.edit("rules/terms.md", "CT-2. A codelist", "CT-3. A codelist")
        self.repo.release("1.0.0", candidate=1)
        status, output = self.repo.check()
        self.assertEqual(status, 0, output)
        self.assertEqual(
            output.splitlines(),
            [
                "Breaking changes against yamaa-v0.5.0, for the release notes "
                "of 1.0.0:",
                f"{REGISTRY}: (validation, alpha_failed, CT-2): removed",
                f"{REGISTRY}: (derivation, beta_failed, CT-2): removed",
                "rules: CT-2: removed",
                "Additions against yamaa-v0.5.0:",
                f"{REGISTRY}: (derivation, beta_failed, null): added",
                "rules: CT-3: added",
                "PASS: 1.0.0 release candidate 1 starts major 1, so the check "
                "lists its 3 breaking changes against yamaa-v0.5.0 for the "
                "release notes and refuses none; 2 additions",
            ],
        )

    def test_the_same_major_refuses_a_removed_card_unless_excepted(self):
        self.repo.tag()
        self.repo.edit("rules/terms.md", "CT-2. A codelist", "CT-3. A codelist")
        self.repo.release("1.0.1")
        status, output = self.repo.check()
        self.assertEqual(status, 1, output)
        self.assertEqual(
            output.splitlines(),
            [
                f"Breaking changes against {TAG}:",
                "rules: CT-2: removed",
                f"Additions against {TAG}:",
                "rules: CT-3: added",
                f"ERROR: 1 breaking change against {TAG}, the newest release of "
                "major 1. Only a new major release may break the frozen "
                "interface; a reviewed defect fix lists the element it changes "
                "in tools/validation/interface_exceptions.yaml",
            ],
        )
        entry = {"manifest": "rules", "element": "CT-2"}
        self.repo.write(
            STABILITY.EXCEPTIONS,
            yaml.safe_dump({"exceptions": [{**entry, "rule": "CT-1", "issue": 1}]}),
        )
        status, output = self.repo.check()
        self.assertEqual(status, 0, output)
        self.assertEqual(
            output.splitlines(),
            [
                f"Breaking changes against {TAG} that "
                "tools/validation/interface_exceptions.yaml excepts:",
                "rules: CT-2: removed (CT-1, #1)",
                f"Additions against {TAG}:",
                "rules: CT-3: added",
                f"PASS: no breaking change against {TAG}, the newest release of "
                "major 1; 1 addition",
            ],
        )


if __name__ == "__main__":
    unittest.main()

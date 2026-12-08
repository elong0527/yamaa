"""Run the documentation checks and tests, dashboard generation or the strict
site build."""

import argparse
import subprocess
import sys
from pathlib import Path

from tools.paths import ROOT

# The page ownership and benchmark dashboard tests.
TESTS = (
    "tools.tests.test_canonical_pages",
    "tools.tests.test_build_index",
    "tools.tests.test_generate",
    "tools.tests.test_mapping_doc",
)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("test", "dashboards", "build"))
    parser.add_argument("--output-dir", type=Path)
    args = parser.parse_args(argv)
    if args.output_dir and args.command != "dashboards":
        parser.error("--output-dir is supported only for dashboards")
    if args.command == "test":
        # The rule card, documentation and site example checks, which need no
        # engine build, then the tests.
        commands = [
            ["-m", "tools.commands.repository", "docs"],
            ["-m", "unittest", *TESTS],
        ]
    elif args.command == "dashboards":
        command = ["-m", "tools.benchmark_docs.generate", "--all", "--quiet"]
        if args.output_dir:
            command += ["--output-dir", str(args.output_dir.resolve())]
        commands = [command]
    else:
        commands = [["-m", "mkdocs", "build", "--strict"]]
    for command in commands:
        subprocess.run([sys.executable, *command], cwd=ROOT, check=True)


if __name__ == "__main__":
    main()

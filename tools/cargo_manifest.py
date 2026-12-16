"""What the repository's tools share about a Cargo manifest.

This module imports nothing, so a tool that a workflow step runs without the
tooling environment, such as the release selector, can read it (#3347).
"""

# The tables in which a manifest declares dependencies, at its top level and
# under each `[target.<name>]`. Cargo still reads the underscore spellings of
# the last two.
DEPENDENCY_TABLES = (
    "dependencies",
    "build-dependencies",
    "build_dependencies",
    "dev-dependencies",
    "dev_dependencies",
)

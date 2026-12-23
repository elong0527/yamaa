"""Freeze a release's tasks on Harbor Hub, tagged with its version.

A release freezes its benchmarks at its git tag; this publishes the tasks
built from them. Every prompted benchmark becomes a task of each language and
prompt tier, and each language and tier a dataset that pins its tasks'
versions. Tasks and datasets are private to the yamaa organization and carry
the release's version as their Hub tag, so `<dataset>@1.0.0` names the
snapshot whatever `latest` moves on to.

Without --publish, the tasks are only built. A snapshot is published once,
from a clean checkout of the release's tag. After an interruption, run it
again: a dataset that already carries the tag is left as it is.
"""

from __future__ import annotations

import argparse
import asyncio
import shutil
import sys
import tomllib
from collections import defaultdict
from pathlib import Path

from evaluations.harbor import build, hub, leaderboard
from tools.packaging import release_identity


def build_groups(out: Path, names: list[str] | None = None) -> dict:
    """Build every language and tier of `names`, by default each prompted
    benchmark, grouped by Hub dataset. An unsupported one fails the build,
    except where its metadata leaves it out of the opensas track."""
    names = names or sorted(p.parent.name for p in build.PROMPTS.glob("*/full.md"))
    excluded = build.opensas_exclusions()
    tasks_dir = out / "tasks"
    if tasks_dir.exists():
        shutil.rmtree(tasks_dir)
    commit = build.git_commit()
    groups = defaultdict(list)
    for language in build.LANGUAGES:
        supported = [n for n in names if language != "opensas" or n not in excluded]
        tasks, _ = build.build_selection(
            supported,
            languages=[language],
            tasks_dir=tasks_dir,
            image=None,
            commit=commit,
            strict=True,
            tiers=tuple(build.TIERS),
        )
        for task in tasks:
            config = tomllib.loads((task / "task.toml").read_text(encoding="utf-8"))
            tier = config["metadata"]["prompt"]
            source = build.dataset_name(build.DATASET_PREFIX, language, tier)
            groups[source].append(
                (config["task"]["name"], {"path": str(task), "task": config})
            )
    return dict(groups)


def ranking_board(entries: list, boards: list[dict]) -> str | None:
    """The leaderboard whose tasks are exactly a dataset's: a model job over
    the dataset is ranked there, and nowhere without one."""
    tasks = sorted(name.split("/", 1)[1] for name, _ in entries)
    return next((b["harbor"]["name"] for b in boards if b["tasks"] == tasks), None)


def publication_errors(root: Path = build.ROOT) -> list[str]:
    """Every reason the checkout at `root` has no snapshot to publish."""
    identity = release_identity.read(root)
    if identity.candidate is not None:
        return [f"release {identity} is a candidate: only a final release is frozen"]
    return release_identity.checkout_errors("the Harbor tasks", root)


async def frozen(client, source: str, release: str) -> bool:
    """Whether the dataset already has a version tagged with the release."""
    from harbor_client.errors import ApiError

    try:
        await hub.dataset_version(client, source, release)
    except ApiError as error:
        if error.status_code != 404:
            raise
        return False
    return True


async def publish(groups: dict, out: Path, release: str) -> list[dict]:
    from harbor.api.client import create_client

    remaining = {}
    async with create_client(require_auth=True) as client:
        for source, entries in sorted(groups.items()):
            if await frozen(client, source, release):
                print(f"{source}@{release} is already published and stays as it is")
            else:
                remaining[source] = entries
    if not remaining:
        return []
    return await hub.publish_datasets(remaining, out / "hub-datasets", release)


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--out", type=Path, required=True, help="a directory outside the checkout"
    )
    parser.add_argument(
        "--publish",
        action="store_true",
        help="publish the snapshot privately to Harbor Hub",
    )
    args = parser.parse_args(argv)
    out = args.out.resolve()
    if out.is_relative_to(build.ROOT):
        parser.error("--out must be outside the checkout")
    if args.publish and (errors := publication_errors()):
        sys.exit("\n".join(errors))
    release = build.task_version()
    groups = build_groups(out)
    boards = leaderboard.load_leaderboards()
    for source, entries in sorted(groups.items()):
        board = ranking_board(entries, boards)
        ranked = f"ranked on {board}" if board else "no leaderboard ranks all of them"
        print(f"built {source}@{release}: {len(entries)} tasks, {ranked}")
    if args.publish:
        asyncio.run(publish(groups, out, release))


if __name__ == "__main__":
    main()

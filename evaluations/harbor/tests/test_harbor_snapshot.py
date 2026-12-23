"""A release's snapshot: which tasks it holds, and when it may be published.

Seam: Harbor Hub is outside every fixture home, so its publisher is a stand-in
here, and no test reaches the network.
"""

from __future__ import annotations

import asyncio
import contextlib
import importlib
import re

import pytest

from evaluations.harbor import build, hub, leaderboard, snapshot
from tools.packaging import release_identity

NAMES = ["adam-adsl-age-group", "sdtm-dm-basic"]


def test_a_snapshot_holds_every_language_and_tier_at_the_release_version(
    tmp_path, monkeypatch
):
    excluded = {NAMES[1]: "opensas cannot run this case"}
    monkeypatch.setattr(build, "opensas_exclusions", lambda: excluded)
    groups = snapshot.build_groups(tmp_path, NAMES)
    assert {
        source: [name for name, _ in entries] for source, entries in groups.items()
    } == {
        build.dataset_name(build.DATASET_PREFIX, language, tier): [
            f"yamaa/{build.task_name(name, language, tier)}"
            for name in NAMES
            if language != "opensas" or name not in excluded
        ]
        for language in build.LANGUAGES
        for tier in build.TIERS
    }
    assert {
        entry["task"]["task"]["version"]
        for entries in groups.values()
        for _, entry in entries
    } == {release_identity.read().cargo}


def test_a_dataset_is_ranked_only_where_a_board_holds_exactly_its_tasks():
    boards = leaderboard.load_leaderboards()
    board = next(b for b in boards if b["harbor"]["name"] == "sdtm-adam-v7-brief-r")
    entries = [(f"yamaa/{task}", {}) for task in reversed(board["tasks"])]
    assert snapshot.ranking_board(entries, boards) == "sdtm-adam-v7-brief-r"
    assert snapshot.ranking_board(entries[1:], boards) is None


def test_only_the_final_release_at_its_tag_is_published(monkeypatch):
    identity = release_identity.Identity("1.0.0", 2)
    monkeypatch.setattr(release_identity, "read", lambda root: identity)
    assert snapshot.publication_errors() == [
        "release 1.0.0 release candidate 2 is a candidate: only a final release "
        "is frozen"
    ]
    identity = release_identity.Identity("1.0.0")
    monkeypatch.setattr(
        release_identity, "checkout_errors", lambda what, root: [f"{what} refused"]
    )
    assert snapshot.publication_errors() == ["the Harbor tasks refused"]


def test_a_refused_checkout_builds_and_publishes_nothing(tmp_path, monkeypatch):
    monkeypatch.setattr(snapshot, "publication_errors", lambda: ["not the release"])
    monkeypatch.setattr(
        snapshot, "build_groups", lambda out: pytest.fail("built a refused snapshot")
    )
    with pytest.raises(SystemExit, match="not the release"):
        snapshot.main(["--out", str(tmp_path), "--publish"])


def test_a_dataset_already_frozen_is_left_as_it_is(tmp_path, monkeypatch):
    pytest.importorskip("harbor")
    api = importlib.import_module("harbor.api.client")
    errors = importlib.import_module("harbor_client.errors")

    async def dataset_version(client, source, ref):
        assert (client, ref) == ("client", "1.0.0")
        if source != "yamaa/done":
            raise errors.ApiError(status_code=404, body={})

    published = []

    async def publish_datasets(groups, root, release):
        published.append((groups, root, release))
        return []

    monkeypatch.setattr(
        api, "create_client", lambda *, require_auth: contextlib.nullcontext("client")
    )
    monkeypatch.setattr(hub, "dataset_version", dataset_version)
    monkeypatch.setattr(hub, "publish_datasets", publish_datasets)
    groups = {"yamaa/done": ["old"], "yamaa/open": ["new"]}
    asyncio.run(snapshot.publish(groups, tmp_path, "1.0.0"))
    assert published == [({"yamaa/open": ["new"]}, tmp_path / "hub-datasets", "1.0.0")]


def test_a_snapshot_is_built_outside_the_checkout(capsys):
    with pytest.raises(SystemExit):
        snapshot.main(["--out", str(build.ROOT / "snapshot")])
    assert re.search(r"--out must be outside the checkout", capsys.readouterr().err)

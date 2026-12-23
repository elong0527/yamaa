"""Publish immutable task snapshots and verify their jobs' dataset associations.

Harbor owns its package manifests and version resolution. yamaa records the
returned dataset revisions and IDs and never computes its own content identity.
"""

from __future__ import annotations

import asyncio
import json
import sys
from collections import defaultdict
from pathlib import Path


def prepare_job_leaderboards(job_dir: Path, datasets: list[dict]) -> list[dict]:
    """Calculate ranked rows from complete local evidence before any cleanup."""
    from evaluations.harbor.leaderboard import (
        collect,
        definition_for,
        load_leaderboards,
        rows_for,
    )

    try:
        run = collect(job_dir)
    except SystemExit as error:
        raise ValueError(str(error)) from error
    submissions = []
    for dataset in datasets:
        task_names = {name.split("/", 1)[1] for name in dataset["task_names"]}
        boards = [b for b in load_leaderboards() if set(b["tasks"]) == task_names]
        if len(boards) != 1:
            raise ValueError(
                "a ranked job must cover one complete leaderboard task set"
            )
        board = boards[0]
        run["leaderboards"] = [board["harbor"]["name"]]
        try:
            rows = rows_for(board, [run])
        except SystemExit as error:
            raise ValueError(str(error)) from error
        definition = definition_for(board, rows, dataset["name"])
        definition["dataset_version_ids"] = [dataset["version_id"]]
        submissions.append(
            {
                "definition": definition,
                "row": {
                    k: rows[0][k]
                    for k in ("metadata", "metrics", "status", "trial_ids")
                },
            }
        )
    if not submissions:
        raise ValueError("a ranked job must have a dataset")
    return submissions


PAGE_SIZE = 100


async def dataset_version(client, source: str, ref: str):
    """The version of a dataset a revision or tag names, with its tasks."""
    organization, name = source.split("/")
    return await client.packages.get_version_manifest(
        organization_name=organization, name=name, ref=ref
    )


async def _leaderboard_rows(client, board_id: str) -> list:
    rows = []
    async for page in client.list_rows(leaderboard_id=board_id, page_size=PAGE_SIZE):
        rows.extend(page.items)
    return rows


def _own_metrics(metrics: dict) -> dict:
    from evaluations.harbor.leaderboard import NEIGHBOUR_KEYS

    return {k: v for k, v in metrics.items() if k not in NEIGHBOUR_KEYS}


def _differs(row, desired: dict) -> bool:
    return (
        row.metadata != desired["metadata"]
        or row.status != desired["status"]
        or _own_metrics(row.metrics) != _own_metrics(desired["metrics"])
    )


async def _compare_neighbours(client, board) -> None:
    """Rewrite each row's comparison with the row above, which changes when
    any row of the board arrives or changes."""
    from evaluations.harbor.leaderboard import NEIGHBOUR_KEYS, compare_neighbours

    rows = await _leaderboard_rows(client, board.id)
    rows = [r for r in rows if "reward" in (getattr(r, "metrics", None) or {})]
    found = compare_neighbours(
        [{"metrics": r.metrics, "status": r.status} for r in rows], board.rank_by
    )
    updates = [
        {
            "id": row.id,
            "expected_updated_at": row.updated_at,
            "metadata": row.metadata,
            "metrics": {**row.metrics, **fields},
            "status": row.status,
        }
        for row, fields in zip(rows, found, strict=True)
        if any(row.metrics.get(key) != fields[key] for key in NEIGHBOUR_KEYS)
    ]
    if updates:
        await client.update_rows({"leaderboard_id": board.id, "rows": updates})


async def publish_job_leaderboards(submissions: list[dict]) -> list[dict]:
    """Publish once per job, then confirm scores, ranking, versions and trial links."""
    from harbor.hub.leaderboards import (
        LeaderboardClient,
        LeaderboardCreateConfig,
        LeaderboardDefinitionUpdateConfig,
        LeaderboardRowCreate,
    )

    client = LeaderboardClient()
    published = []
    for submission in submissions:
        definition = LeaderboardCreateConfig.model_validate(
            submission["definition"]
        ).to_request()
        desired = LeaderboardRowCreate.model_validate(submission["row"]).to_request()
        if definition["rank_by"][0]["accessor"] != "metrics.reward":
            raise ValueError("task pass rate must be the primary leaderboard score")
        package, name = definition["package"], definition["name"]
        existing = [
            b for b in await client.list_leaderboards(package=package) if b.name == name
        ]
        if len(existing) > 1:
            raise RuntimeError("Harbor returned duplicate leaderboard identities")
        if existing:
            board = await client.get(leaderboard_id=existing[0].id)
            for key in ("yamaa_commit", "image_reference", "verifier_image_reference"):
                actual = (
                    board.metadata_schema.get("properties", {})
                    .get(key, {})
                    .get("const")
                )
                expected = definition["metadata_schema"]["properties"][key]["const"]
                if actual != expected:
                    raise ValueError(
                        "existing leaderboard covers a different task release or runtime"
                    )
            changes = {
                k: v
                for k, v in definition.items()
                if k not in ("package", "name", "dataset_version_ids")
                and getattr(board, k) != v
            }
            versions = sorted(
                set(board.dataset_version_ids or [])
                | set(definition["dataset_version_ids"])
            )
            if set(versions) != set(board.dataset_version_ids or []):
                changes["dataset_version_ids"] = versions
            if changes:
                update = LeaderboardDefinitionUpdateConfig.model_validate(
                    changes
                ).to_request()
                await client.update_definition(
                    {
                        "leaderboard_id": board.id,
                        "expected_updated_at": board.updated_at,
                        **update,
                    }
                )
        else:
            board = await client.create(definition)

        rows = await _leaderboard_rows(client, board.id)
        matches = [
            r for r in rows if r.metadata.get("job_id") == desired["metadata"]["job_id"]
        ]
        if len(matches) > 1:
            raise RuntimeError("the job already has duplicate leaderboard rows")
        if not matches:
            await client.create_rows({"leaderboard_id": board.id, "rows": [desired]})
            rows = await _leaderboard_rows(client, board.id)
            matches = [
                r
                for r in rows
                if r.metadata.get("job_id") == desired["metadata"]["job_id"]
            ]
        if len(matches) != 1:
            raise RuntimeError("Harbor has not confirmed the job's leaderboard row")
        row = matches[0]
        if _differs(row, desired):
            await client.update_rows(
                {
                    "leaderboard_id": board.id,
                    "rows": [
                        {
                            "id": row.id,
                            "expected_updated_at": row.updated_at,
                            "metadata": desired["metadata"],
                            "metrics": desired["metrics"],
                            "status": desired["status"],
                        }
                    ],
                }
            )
            row = await client.get_row(row.id)
        linked = set()
        async for page in client.list_row_trials(row.id, page_size=PAGE_SIZE):
            linked.update(t.trial_id for t in page.items)
        if linked != set(desired["trial_ids"]):
            raise RuntimeError("Harbor has not confirmed every leaderboard trial link")
        board = await client.get(leaderboard_id=board.id)
        await _compare_neighbours(client, board)
        row = await client.get_row(row.id)
        if (
            _differs(row, desired)
            or any(
                getattr(board, key) != definition[key]
                for key in (
                    "rank_by",
                    "columns",
                    "metadata_schema",
                    "metrics_schema",
                    "visibility",
                )
            )
            or not set(definition["dataset_version_ids"])
            <= set(board.dataset_version_ids or [])
        ):
            raise RuntimeError(
                "Harbor has not confirmed the leaderboard scores and definition"
            )
        published.append(
            {
                "id": board.id,
                "name": name,
                "package": package,
                "row_id": row.id,
                "url": f"https://hub.harborframework.com/datasets/{package}?tab=leaderboard&leaderboard={name}",
                "primary_metric": "reward",
                "task_pass_rate": row.metrics["reward"],
                "passed_trials": row.metrics["n_passed_trials"],
                "total_trials": row.metrics["n_trials"],
            }
        )
    if not published:
        raise ValueError("a ranked job must have a leaderboard submission")
    return published


async def harbor_command(log: Path, *args: str) -> None:
    """Use the job's installed Harbor CLI to write its native dataset manifest."""
    with log.open("a") as output:
        process = await asyncio.create_subprocess_exec(
            sys.executable,
            "-c",
            "from harbor.cli.main import app; app()",
            *args,
            stdout=output,
            stderr=output,
        )
        if await process.wait():
            raise RuntimeError(f"Harbor {args[0]} failed; see {log}")


async def publish_job_datasets(job_dir: Path) -> list[dict]:
    """Publish exactly the preserved tasks, grouped by language and prompt tier."""
    from harbor.models.dataset.manifest import DatasetInfo

    manifest = json.loads((job_dir / "evaluation.json").read_text())
    groups = defaultdict(list)
    for name, entry in manifest["tasks"].items():
        metadata = entry["task"]["metadata"]
        tier, language = metadata["prompt"], metadata["language"]
        if tier not in ("full", "conventions", "brief") or language not in (
            "python",
            "r",
            "opensas",
        ):
            raise ValueError("unknown language or prompt tier in job evidence")
        suffix = language if tier == "full" else f"{tier}-{language}"
        source = entry.get("source") or f"yamaa/yamaa-sdtm-adam-{suffix}"
        if not source.startswith("yamaa/") or source.count("/") != 1:
            raise ValueError("model datasets must belong to the yamaa organization")
        DatasetInfo(name=source)
        groups[source].append((name, entry))
    if not groups:
        raise ValueError("no preserved tasks to publish")
    for entries in groups.values():
        tracks = {
            (e["task"]["metadata"]["prompt"], e["task"]["metadata"]["language"])
            for _, e in entries
        }
        if len(tracks) != 1:
            raise ValueError("a dataset must have one language and prompt tier")
    return await publish_datasets(groups, job_dir / "hub-datasets")


async def publish_datasets(
    groups: dict[str, list[tuple[str, dict]]], root: Path, release: str | None = None
) -> list[dict]:
    """Publish each dataset's tasks, then the dataset that pins their versions.

    A `release` tags every task and dataset with its version, such as 1.0.0,
    and the dataset's page names it.
    """
    from harbor.api.client import create_client
    from harbor.models.dataset.manifest import DatasetManifest
    from harbor.publisher.publisher import Publisher

    tags = {release} if release else set()
    publisher = Publisher()
    semaphore = asyncio.Semaphore(12)

    async def publish_task(entry):
        async with semaphore:
            await publisher.publish_task(
                Path(entry["path"]), tags=tags, visibility="private"
            )

    await asyncio.gather(
        *(publish_task(entry) for entries in groups.values() for _, entry in entries)
    )
    datasets = []
    root.mkdir(exist_ok=True)
    for source, entries in sorted(groups.items()):
        folder = root / source.split("/")[1]
        log = root / "publish.log"
        if not (folder / "dataset.toml").exists():
            await harbor_command(log, "dataset", "init", source, "-o", str(folder))
        task_names = sorted(name for name, _ in entries)
        commits = sorted({e["task"]["metadata"]["yamaa_commit"] for _, e in entries})
        (folder / "README.md").write_text(
            f"# {source}\n\n"
            f"{len(entries)} yamaa SDTM and ADaM benchmark tasks"
            f"{f', frozen with yamaa {release}' if release else ''}.\n\n"
            f"Tasks from: {', '.join(f'`{commit}`' for commit in commits)}.\n\n"
            + "\n".join(f"- `{name}`" for name in task_names)
            + "\n"
        )
        await harbor_command(
            log, "add", *(e["path"] for _, e in entries), "--to", str(folder)
        )
        native = DatasetManifest.from_toml_file(folder / "dataset.toml")
        if sorted(t.name for t in native.tasks) != task_names:
            raise ValueError("dataset manifest does not match the preserved task set")
        published = await publisher.publish_dataset(
            folder, tags=tags, visibility="private"
        )
        async with create_client(require_auth=True) as client:
            version = await dataset_version(client, source, str(published.revision))
        datasets.append(
            {
                "name": source,
                "revision": version.revision,
                "version_id": version.id,
                "task_names": task_names,
                "url": f"https://hub.harborframework.com/datasets/{source}",
            }
        )
        print(f"Published {source} revision {version.revision}: {len(entries)} tasks")
    return datasets


async def uploaded_job(job_id: str) -> dict:
    """What the Hub holds of a job: whether it is finished and archived, how
    many trials it plans, and whether each trial has its archive."""
    from harbor.api.client import create_client
    from harbor_client.errors import ApiError

    async with create_client(require_auth=True) as client:
        overview = await client.jobs.get_overview(
            job_ids=json.dumps([job_id]), force_combined="false"
        )
        try:
            await client.jobs.get_artifact_download(
                job_id=job_id, artifact_type="archive"
            )
            archived = True
        except ApiError as error:
            if error.status_code != 404:
                raise
            archived = False
        semaphore = asyncio.Semaphore(12)

        async def trial_archived(trial_id: str) -> bool:
            async with semaphore:
                detail = (await client.trials.get(trial_id=trial_id)).trial
            return bool(detail.artifacts.get("archive"))

        ids = [
            trial.id
            async for trial in client.trials.list(
                job_id=job_id, page_size=str(PAGE_SIZE)
            )
        ]
        archives = await asyncio.gather(*(trial_archived(i) for i in ids))
    return {
        "archived": archived,
        "finished_at": overview.finished_at,
        "planned_trials": overview.n_planned_trials,
        "trials": dict(zip(ids, archives, strict=True)),
    }


async def confirm_job_datasets(
    job_id: str, datasets: list[dict], expected: int
) -> None:
    """Require every uploaded trial to answer a task version its dataset pins.

    A trial names its dataset before it runs (`run.preserve_tasks`), and the
    Hub reads the job's datasets from its trials.
    """
    from harbor.api.client import create_client

    if not datasets:
        raise ValueError("a model job must have a published dataset")
    async with create_client(require_auth=True) as client:
        pinned = {}
        for dataset in datasets:
            version = await dataset_version(
                client, dataset["name"], str(dataset["revision"])
            )
            if version.id != dataset["version_id"]:
                raise ValueError("Harbor resolved a different dataset revision")
            if any(not hasattr(task, "content_hash") for task in version.tasks):
                raise ValueError("a dataset task version is missing or inaccessible")
            # Compare Harbor's native version keys without deriving new identities.
            own = {
                f"{task.organization_name}/{task.task_name}": (
                    dataset["name"],
                    _version_key(task.content_hash),
                )
                for task in version.tasks
            }
            if sorted(own) != dataset["task_names"] or len(own) != len(version.tasks):
                raise ValueError("published dataset does not match the job's task set")
            if set(own) & set(pinned):
                raise ValueError("a job task belongs to more than one declared dataset")
            pinned.update(own)
        answered = [
            (trial.task.name, trial.task.source, _version_key(trial.task.digest))
            async for trial in client.trials.list(
                job_id=job_id, page_size=str(PAGE_SIZE)
            )
        ]
        if (
            len(answered) != expected
            or {name for name, _, _ in answered} != set(pinned)
            or any(pinned[name] != (source, key) for name, source, key in answered)
        ):
            raise ValueError(
                "uploaded trials do not match every published task version"
            )
        # The overview's own dataset list names the task folders of a local job.
        sources = (await client.jobs.get(job_id=job_id)).job.sources
    if set(sources or []) != {d["name"] for d in datasets}:
        raise RuntimeError("Harbor Hub has not confirmed the job's dataset links")


def _version_key(key: str) -> str:
    """Harbor writes one version key with or without its algorithm's prefix."""
    return key.rpartition(":")[2]

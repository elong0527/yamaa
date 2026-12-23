"""A Hub dataset must describe every task actually evaluated by its job."""

from __future__ import annotations

import asyncio
import importlib
import json
from pathlib import Path
from types import SimpleNamespace

import pytest

from evaluations.harbor.tests.test_harbor_evaluation import _load

JOB_ID = "00000000-0000-0000-0000-000000000100"
DATASET = {
    "name": "yamaa/yamaa-sdtm-adam-python",
    "revision": 5,
    "version_id": "dataset-five",
    "task_names": ["yamaa/one", "yamaa/two"],
}


@pytest.fixture
def hub():
    return _load("hub")


@pytest.fixture
def remote(monkeypatch):
    pytest.importorskip("harbor")
    api = importlib.import_module("harbor.api.client")
    errors = importlib.import_module("harbor_client.errors")

    def member(name, key):
        return SimpleNamespace(
            organization_name="yamaa", task_name=name, content_hash=key
        )

    def trial(name):
        return SimpleNamespace(
            id=f"trial-{name}",
            task=SimpleNamespace(
                name=f"yamaa/{name}",
                source=DATASET["name"],
                digest=f"sha256:native-version-{name}",
            ),
        )

    state = SimpleNamespace(
        members=[member(name, f"native-version-{name}") for name in ("one", "two")],
        version_id="dataset-five",
        trials=[trial("one"), trial("two")],
        archives={"trial-one": "one.tar.gz", "trial-two": "two.tar.gz"},
        job_archive=200,
        sources=[DATASET["name"]],
    )

    class Packages:
        async def get_version_manifest(self, organization_name, name, ref):
            assert (organization_name, name) == ("yamaa", "yamaa-sdtm-adam-python")
            assert ref == "5"
            return SimpleNamespace(id=state.version_id, revision=5, tasks=state.members)

    class Trials:
        async def list(self, job_id, page_size):
            assert job_id == JOB_ID
            for trial in state.trials:
                yield trial

        async def get(self, trial_id):
            archive = state.archives[trial_id]
            artifacts = {"archive": archive} if archive else {}
            return SimpleNamespace(trial=SimpleNamespace(artifacts=artifacts))

    class Jobs:
        async def get_overview(self, job_ids, force_combined):
            assert (json.loads(job_ids), force_combined) == ([JOB_ID], "false")
            return SimpleNamespace(
                finished_at="2026-10-02T12:00:00Z", n_planned_trials=2.0
            )

        async def get(self, job_id):
            assert job_id == JOB_ID
            return SimpleNamespace(job=SimpleNamespace(sources=state.sources))

        async def get_artifact_download(self, job_id, artifact_type):
            assert (job_id, artifact_type) == (JOB_ID, "archive")
            if state.job_archive != 200:
                raise errors.ApiError(status_code=state.job_archive, body={})

    class Client:
        packages, trials, jobs = Packages(), Trials(), Jobs()

        async def __aenter__(self):
            return self

        async def __aexit__(self, *error):
            return None

    def create_client(*, require_auth):
        assert require_auth
        return Client()

    monkeypatch.setattr(api, "create_client", create_client)
    return state


def test_hub_confirms_a_job_answers_exactly_its_datasets_task_versions(hub, remote):
    asyncio.run(hub.confirm_job_datasets(JOB_ID, [DATASET], 2))
    # Every attempt is checked, however many pages the Hub lists them on.
    remote.trials += [remote.trials[0]] * 1001
    asyncio.run(hub.confirm_job_datasets(JOB_ID, [DATASET], 1003))


@pytest.mark.parametrize(
    "mismatch",
    [
        "revision",
        "missing_member",
        "inaccessible",
        "wrong_version",
        "extra_trial",
        "wrong_source",
    ],
)
def test_hub_refuses_a_job_that_does_not_match_its_dataset(hub, remote, mismatch):
    if mismatch == "revision":
        remote.version_id = "another-revision"
    elif mismatch == "missing_member":
        remote.members.pop()
    elif mismatch == "inaccessible":
        remote.members[0] = SimpleNamespace(task_version_id="unavailable")
    elif mismatch == "wrong_version":
        remote.trials[0].task.digest = "sha256:different-native-version"
    elif mismatch == "extra_trial":
        remote.trials.append(remote.trials[0])
    else:
        remote.trials[0].task.source = "yamaa/another-dataset"
    with pytest.raises(ValueError):
        asyncio.run(hub.confirm_job_datasets(JOB_ID, [DATASET], 2))


def test_hub_requires_the_dataset_link_in_the_job_page(hub, remote):
    remote.sources = ["yamaa/another-dataset"]
    with pytest.raises(RuntimeError, match="dataset links"):
        asyncio.run(hub.confirm_job_datasets(JOB_ID, [DATASET], 2))


def test_hub_refuses_to_assign_one_task_to_multiple_datasets(hub, remote):
    with pytest.raises(ValueError, match="more than one"):
        asyncio.run(hub.confirm_job_datasets(JOB_ID, [DATASET, DATASET], 2))


def test_hub_requires_a_declared_dataset(hub, remote):
    with pytest.raises(ValueError, match="published dataset"):
        asyncio.run(hub.confirm_job_datasets(JOB_ID, [], 2))


def test_hub_reports_what_it_holds_of_an_uploaded_job(hub, remote):
    held = {
        "archived": True,
        "finished_at": "2026-10-02T12:00:00Z",
        "planned_trials": 2.0,
        "trials": {"trial-one": True, "trial-two": True},
    }
    assert asyncio.run(hub.uploaded_job(JOB_ID)) == held
    remote.job_archive, remote.archives["trial-two"] = 404, None
    assert asyncio.run(hub.uploaded_job(JOB_ID)) == {
        **held,
        "archived": False,
        "trials": {"trial-one": True, "trial-two": False},
    }


def test_publication_uses_preserved_tasks_and_respects_custom_dataset_names(
    hub, remote, tmp_path, monkeypatch
):
    publisher_module = pytest.importorskip("harbor.publisher.publisher")
    manifest_module = pytest.importorskip("harbor.models.dataset.manifest")
    tasks = {}
    for name in ("one", "two"):
        folder = tmp_path / "task-snapshots" / name
        folder.mkdir(parents=True)
        (folder / "task.toml").write_text("preserved task")
        tasks[f"yamaa/{name}"] = {
            "path": str(folder),
            "source": "yamaa/custom-python",
            "task": {
                "metadata": {
                    "prompt": "full",
                    "language": "python",
                    "yamaa_commit": "source-commit",
                }
            },
        }
    (tmp_path / "evaluation.json").write_text(json.dumps({"tasks": tasks}))
    published_tasks, published_datasets, expected_tags = [], [], set()

    async def dataset_version(client, source, ref):
        assert (source, ref) == ("yamaa/custom-python", "7")
        return SimpleNamespace(id="custom-seven", revision=7)

    class Publisher:
        async def publish_task(self, folder, tags, visibility):
            assert (tags, visibility) == (expected_tags, "private")
            published_tasks.append(folder)

        async def publish_dataset(self, folder, tags, visibility):
            assert (tags, visibility) == (expected_tags, "private")
            assert "source-commit" in (folder / "README.md").read_text()
            published_datasets.append(folder)
            return SimpleNamespace(revision=7)

    async def command(log, *args):
        if args[0] == "dataset":
            folder = Path(args[-1])
            folder.mkdir()
            (folder / "dataset.toml").write_text("native Harbor manifest")

    monkeypatch.setattr(publisher_module, "Publisher", Publisher)
    monkeypatch.setattr(hub, "harbor_command", command)
    monkeypatch.setattr(hub, "dataset_version", dataset_version)
    monkeypatch.setattr(
        manifest_module.DatasetManifest,
        "from_toml_file",
        lambda path: SimpleNamespace(tasks=[SimpleNamespace(name=n) for n in tasks]),
    )
    datasets = asyncio.run(hub.publish_job_datasets(tmp_path))
    assert sorted(published_tasks) == sorted(Path(t["path"]) for t in tasks.values())
    assert len(published_datasets) == 1
    assert datasets[0]["name"] == "yamaa/custom-python"
    assert datasets[0]["revision"] == 7 and datasets[0]["version_id"] == "custom-seven"
    assert datasets[0]["task_names"] == sorted(tasks)

    # A release's snapshot publishes the same tasks, each under its tag.
    expected_tags.add("1.0.0")
    published_tasks.clear()
    groups = {"yamaa/custom-python": list(tasks.items())}
    asyncio.run(hub.publish_datasets(groups, tmp_path / "snapshot", "1.0.0"))
    assert sorted(published_tasks) == sorted(Path(t["path"]) for t in tasks.values())
    assert (
        "2 yamaa SDTM and ADaM benchmark tasks, frozen with yamaa 1.0.0."
        in (published_datasets[1] / "README.md").read_text()
    )


@pytest.mark.parametrize("source", ["yamaa/..", "another-org/dataset"])
def test_publication_rejects_unsafe_or_foreign_dataset_names_before_upload(
    hub, tmp_path, monkeypatch, source
):
    publisher_module = pytest.importorskip("harbor.publisher.publisher")
    (tmp_path / "evaluation.json").write_text(
        json.dumps(
            {
                "tasks": {
                    "yamaa/one": {
                        "path": "unused",
                        "source": source,
                        "task": {"metadata": {"prompt": "full", "language": "python"}},
                    }
                }
            }
        )
    )

    def unexpected():
        pytest.fail("invalid dataset names reached the publisher")

    monkeypatch.setattr(publisher_module, "Publisher", unexpected)
    with pytest.raises(ValueError):
        asyncio.run(hub.publish_job_datasets(tmp_path))

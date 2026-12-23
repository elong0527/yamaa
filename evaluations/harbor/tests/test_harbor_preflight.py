"""Keep preflight bounded and publish complete model jobs without losing attempts."""

from __future__ import annotations

import asyncio
import json
import shlex
import shutil
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

from evaluations.harbor.tests.test_harbor_evaluation import (
    _exclude_from_opensas,
    _load,
    build,
)

JOB_ID = "00000000-0000-0000-0000-000000000100"
TRIAL_IDS = [
    "00000000-0000-0000-0000-000000000001",
    "00000000-0000-0000-0000-000000000002",
]
DATASETS = [
    {
        "name": "yamaa/yamaa-sdtm-adam-python",
        "revision": 5,
        "version_id": "dataset-version",
        "task_names": ["yamaa/one", "yamaa/two"],
    }
]


@pytest.fixture(autouse=True)
def hub(monkeypatch):
    module = _load("hub")
    monkeypatch.setitem(sys.modules, "evaluations.harbor.hub", module)

    async def publish(job_dir):
        return DATASETS

    async def link(job_id, datasets, expected):
        assert job_id == JOB_ID and datasets == DATASETS and expected == 2

    monkeypatch.setattr(module, "publish_job_datasets", publish)
    monkeypatch.setattr(module, "confirm_job_datasets", link)

    async def rank(submissions):
        assert submissions == [
            {"row": {"trial_ids": TRIAL_IDS, "metadata": {"job_id": JOB_ID}}}
        ]
        return [{"url": "https://hub.harborframework.com/leaderboards/test"}]

    monkeypatch.setattr(
        module,
        "prepare_job_leaderboards",
        lambda *_: [{"row": {"trial_ids": TRIAL_IDS, "metadata": {"job_id": JOB_ID}}}],
    )
    monkeypatch.setattr(module, "publish_job_leaderboards", rank)
    return module


@pytest.fixture
def smoke(monkeypatch):
    monkeypatch.setitem(sys.modules, "evaluations.harbor.build", build)
    return _load("smoke")


def test_preflight_sample_is_bounded_unique_and_reproducible(smoke):
    candidates = [Path(f"task-{i:03}") for i in range(100)]
    selected = smoke.sample_tasks(candidates, 42)
    assert len(selected) == len(set(selected)) == 10
    assert set(selected) <= set(candidates)
    assert selected == smoke.sample_tasks(list(reversed(candidates)), 42)
    assert selected != smoke.sample_tasks(candidates, 43)
    assert smoke.sample_tasks(candidates[:6], 42) == candidates[:6]


@pytest.mark.parametrize("all_cases", [False, True])
@pytest.mark.parametrize("selection_mode", [None, "cli", "file"])
def test_preflight_runs_both_agents_on_the_saved_selection(
    tmp_path, monkeypatch, smoke, all_cases, selection_mode
):
    tasks = []
    names = ["adam-adsl-age-group-python", *[f"task-{i:02}-r" for i in range(14)]]
    for name in names:
        task = tmp_path / "tasks" / name
        (task / "tests").mkdir(parents=True)
        (task / "task.toml").write_text(f'[task]\nname = "yamaa/{name}"\n')
        (task / "tests/contract.json").write_text('{"challenge_required": true}')
        tasks.append(task)
    built_names = []

    def build_selected(names, **kwargs):
        built_names.extend(names)
        return tasks, []

    monkeypatch.setattr(build, "build_selection", build_selected)
    monkeypatch.setattr(build, "git_commit", lambda: "test")
    runner = _load("run")
    jobs = []

    def run_command(command, **kwargs):
        if command[0] == "docker":
            return SimpleNamespace(returncode=0)
        config = json.loads(Path(command[-1]).read_text())
        jobs.append(config)
        agent = config["agents"][0]["name"]
        job_dir = Path(config["jobs_dir"]) / agent
        saved = runner.preserve_tasks(config, job_dir)
        manifest = json.loads((job_dir / "evaluation.json").read_text())["tasks"]
        for entry in saved["tasks"]:
            task = Path(entry["path"])
            name = f"yamaa/{task.name}"
            trial = job_dir / task.name
            verifier = trial / "verifier"
            verifier.mkdir(parents=True)
            shutil.copyfile(task / "task.toml", verifier / "task.toml")
            (verifier / "evaluation.json").write_text(
                json.dumps(
                    {
                        "task": manifest[name],
                        "expected_tasks": sorted(manifest),
                        "n_attempts": 1,
                    }
                )
            )
            (trial / "result.json").write_text(
                json.dumps(
                    {
                        "task_name": name,
                        "config": {"task": entry},
                        "verifier_result": {
                            "rewards": {
                                "reward": float(agent == "oracle"),
                                "challenge_checked": float(agent == "oracle"),
                            }
                        },
                    }
                )
            )
        return SimpleNamespace(returncode=0)

    monkeypatch.setattr(smoke.subprocess, "run", run_command)
    selected = ["adam-adsl-age-group", "adam-adtte-dor"]
    selection_args = []
    if selection_mode == "cli":
        selection_args = ["--benchmarks", *selected]
    elif selection_mode == "file":
        selection_file = tmp_path / "selected.json"
        selection_file.write_text(json.dumps([*reversed(selected), selected[0]]))
        selection_args = ["--benchmarks-file", str(selection_file)]
    monkeypatch.setattr(
        sys,
        "argv",
        [
            "smoke.py",
            "--out",
            str(tmp_path),
            "--seed",
            "42",
            *selection_args,
            *(["--all-cases"] if all_cases else []),
        ],
    )
    smoke.main()
    sample = json.loads((tmp_path / "sample.json").read_text())
    expected_names = (
        selected
        if selection_mode
        else sorted(path.parent.name for path in build.PROMPTS.glob("*/full.md"))
    )
    assert built_names == sample["benchmarks"] == expected_names
    assert sample["seed"] == 42 and sample["candidate_tasks"] == 15
    assert [j["agents"][0]["name"] for j in jobs] == ["oracle", "nop"]
    assert jobs[0]["tasks"] == jobs[1]["tasks"]
    assert [Path(t["path"]).name for t in jobs[0]["tasks"]] == sample["tasks"]
    assert len(jobs[0]["tasks"]) == (15 if all_cases else 10)
    assert sample["selection"] == ("all" if all_cases else "sample")
    summary = json.loads((tmp_path / "summary.json").read_text())
    assert summary["failures"] == []


@pytest.mark.parametrize("allow_empty", [False, True])
def test_restricted_opensas_exclusion_is_recorded_without_running_unrelated_cases(
    tmp_path, monkeypatch, smoke, allow_empty
):
    monkeypatch.setattr(build, "git_commit", lambda: "test")
    name, reason = "adam-adsl-age-group", "opensas cannot run this case"
    _exclude_from_opensas(monkeypatch, name, reason)
    calls = []
    monkeypatch.setattr(
        smoke.subprocess, "run", lambda *args, **kwargs: calls.append(args)
    )
    monkeypatch.setattr(
        sys,
        "argv",
        [
            "smoke.py",
            "--out",
            str(tmp_path),
            "--benchmarks",
            name,
            "--language",
            "opensas",
            "--all-cases",
            *(["--allow-empty"] if allow_empty else []),
        ],
    )
    if allow_empty:
        smoke.main()
        sample = json.loads((tmp_path / "sample.json").read_text())
        assert sample["benchmarks"] == [name]
        assert sample["tasks"] == [] and sample["candidate_tasks"] == 0
        assert reason in sample["skipped"][0]
        assert json.loads((tmp_path / "summary.json").read_text())["agents"] == {}
    else:
        with pytest.raises(RuntimeError, match="no buildable tasks"):
            smoke.main()
    assert calls == []


def test_restricted_preflight_builds_every_tier_only_for_impacted_benchmarks(
    tmp_path, monkeypatch, smoke
):
    monkeypatch.setattr(build, "git_commit", lambda: "test")

    def stop_before_docker(*args, **kwargs):
        raise RuntimeError("stop before Docker execution")

    monkeypatch.setattr(smoke.subprocess, "run", stop_before_docker)
    selected = ["adam-adsl-age-group", "adam-adtte-dor"]
    monkeypatch.setattr(
        sys,
        "argv",
        [
            "smoke.py",
            "--out",
            str(tmp_path),
            "--benchmarks",
            *selected,
            "--prompt",
            "full",
            "conventions",
            "brief",
            "--all-cases",
        ],
    )
    with pytest.raises(RuntimeError, match="stop before Docker execution"):
        smoke.main()
    expected = {
        f"{benchmark}{suffix}-{language}"
        for benchmark in selected
        for suffix in ("", "-conventions", "-brief")
        for language in ("r", "python")
    }
    sample = json.loads((tmp_path / "sample.json").read_text())
    assert sample["benchmarks"] == selected
    assert sample["candidate_tasks"] == 12
    assert set(sample["tasks"]) == expected
    assert {path.name for path in (tmp_path / "tasks").iterdir()} == expected


def test_allow_empty_cannot_hide_a_broken_full_selection(tmp_path, monkeypatch, smoke):
    monkeypatch.setattr(build, "git_commit", lambda: "test")
    monkeypatch.setattr(build, "build_selection", lambda *a, **kw: ([], []))
    monkeypatch.setattr(
        sys, "argv", ["smoke.py", "--out", str(tmp_path), "--allow-empty"]
    )
    with pytest.raises(RuntimeError, match="no buildable tasks"):
        smoke.main()


@pytest.mark.parametrize("selection", [{"case": "wrong"}, ["../outside"], [None]])
def test_invalid_benchmark_selection_is_rejected_before_building(
    tmp_path, monkeypatch, smoke, selection
):
    selection_file = tmp_path / "selected.json"
    selection_file.write_text(json.dumps(selection))
    monkeypatch.setattr(
        sys,
        "argv",
        ["smoke.py", "--out", str(tmp_path), "--benchmarks-file", str(selection_file)],
    )
    with pytest.raises(SystemExit) as error:
        smoke.main()
    assert error.value.code == 2


@pytest.fixture
def completed_job(tmp_path):
    (tmp_path / "config.json").write_text(
        json.dumps(
            {"agents": [{"name": "opencode-v2", "model_name": "provider/model"}]}
        )
    )
    (tmp_path / "result.json").write_text(
        json.dumps(
            {
                "id": JOB_ID,
                "finished_at": "2026-10-02T12:00:00Z",
                "n_total_trials": 2,
                "stats": {"n_completed_trials": 2, "n_errored_trials": 1},
            }
        )
    )
    for trial_id, (name, exception) in zip(
        TRIAL_IDS, [("passed", None), ("failed", {"type": "APIError"})], strict=True
    ):
        trial = tmp_path / name
        trial.mkdir()
        (trial / "result.json").write_text(
            json.dumps({"id": trial_id, "exception_info": exception})
        )
        (trial / "artifact.txt").write_text("model output")
    for name in ("task-snapshots", ".harbor-upload"):
        (tmp_path / name).mkdir()
        (tmp_path / name / "data.txt").write_text("local cache")
    for name in ("job.log", "lock.json", "evaluation.json"):
        (tmp_path / name).write_text("{}")
    (tmp_path / "notes.txt").write_text("unrelated user notes")
    return tmp_path


@pytest.fixture
def held(hub, monkeypatch):
    """What the Hub holds of the completed job once it is uploaded."""
    state = {
        "archived": True,
        "finished_at": "2026-10-02T12:00:00Z",
        "planned_trials": 2.0,
        "trials": dict.fromkeys(TRIAL_IDS, True),
    }

    async def uploaded_job(job_id):
        assert job_id == JOB_ID
        return state

    monkeypatch.setattr(hub, "uploaded_job", uploaded_job)
    return state


@pytest.mark.parametrize("name", ["", "..", "../outside"])
def test_cleanup_rejects_paths_outside_the_job(completed_job, name):
    runner = _load("run")
    receipt = {
        "status": "uploaded",
        "verified_at": "verified",
        "dataset_verified_at": "verified",
        "datasets": DATASETS,
        "leaderboard_verified_at": "verified",
        "leaderboards": [{"id": "board"}],
        "trial_directories": [name],
    }
    with pytest.raises(ValueError):
        runner.cleanup_uploaded_job(completed_job, receipt)
    assert (completed_job / "passed/artifact.txt").is_file()


def test_cleanup_requires_remote_confirmation(completed_job):
    runner = _load("run")
    with pytest.raises(ValueError, match="confirmed Harbor Hub"):
        runner.cleanup_uploaded_job(completed_job, {"status": "uploaded"})
    assert (completed_job / "passed/artifact.txt").is_file()


def test_cleanup_requires_verified_dataset_links(completed_job):
    runner = _load("run")
    with pytest.raises(ValueError, match="confirmed Harbor Hub"):
        runner.cleanup_uploaded_job(
            completed_job,
            {"status": "uploaded", "verified_at": "verified", "datasets": DATASETS},
        )
    assert (completed_job / "passed/artifact.txt").is_file()


def test_cleanup_requires_verified_leaderboard_scores_and_trial_links(completed_job):
    runner = _load("run")
    with pytest.raises(ValueError, match="confirmed Harbor Hub"):
        runner.cleanup_uploaded_job(
            completed_job,
            {
                "status": "uploaded",
                "verified_at": "verified",
                "dataset_verified_at": "verified",
                "datasets": DATASETS,
            },
        )
    assert (completed_job / "passed/artifact.txt").is_file()


def test_failed_leaderboard_publication_keeps_evidence_and_retries_without_reupload(
    completed_job, monkeypatch, held, hub
):
    uploader = pytest.importorskip("harbor.upload.uploader")
    runner = _load("run")
    uploads = []

    class FakeUploader:
        async def upload_job(self, job_dir, **kwargs):
            uploads.append(job_dir)
            return SimpleNamespace(
                job_id=JOB_ID,
                n_trials_uploaded=2,
                n_trials_skipped=0,
                n_trials_failed=0,
            )

    rank = hub.publish_job_leaderboards

    async def unavailable(submissions):
        raise RuntimeError("leaderboard unavailable")

    monkeypatch.setattr(uploader, "Uploader", FakeUploader)
    monkeypatch.setattr(hub, "publish_job_leaderboards", unavailable)
    assert not asyncio.run(runner.upload_completed_job(completed_job))
    receipt = json.loads((completed_job / "hub-upload.json").read_text())
    assert receipt["verified_at"] and receipt["dataset_verified_at"]
    assert receipt["leaderboard_submissions"] and not receipt.get(
        "leaderboard_verified_at"
    )
    assert (completed_job / "passed/artifact.txt").exists()
    monkeypatch.setattr(hub, "publish_job_leaderboards", rank)
    monkeypatch.setattr(
        hub,
        "prepare_job_leaderboards",
        lambda *_: pytest.fail("retry must reuse preserved scores"),
    )
    assert asyncio.run(runner.upload_completed_job(completed_job))
    assert len(uploads) == 1
    receipt = json.loads((completed_job / "hub-upload.json").read_text())
    assert receipt["leaderboard_verified_at"] and "error" not in receipt
    assert not (completed_job / "passed").exists()


@pytest.mark.parametrize("mismatch", ["job", "missing_attempt", "duplicate_attempt"])
def test_cleanup_refuses_a_cached_submission_for_another_job_or_attempt_set(
    completed_job, monkeypatch, held, hub, mismatch
):
    uploader = pytest.importorskip("harbor.upload.uploader")
    runner = _load("run")

    class FakeUploader:
        async def upload_job(self, *args, **kwargs):
            return SimpleNamespace(
                job_id=JOB_ID,
                n_trials_uploaded=2,
                n_trials_skipped=0,
                n_trials_failed=0,
            )

    row = {"metadata": {"job_id": JOB_ID}, "trial_ids": list(TRIAL_IDS)}
    if mismatch == "job":
        row["metadata"]["job_id"] = "another-job"
    elif mismatch == "missing_attempt":
        row["trial_ids"].pop()
    else:
        row["trial_ids"][1] = row["trial_ids"][0]
    monkeypatch.setattr(uploader, "Uploader", FakeUploader)
    monkeypatch.setattr(hub, "prepare_job_leaderboards", lambda *_: [{"row": row}])
    assert not asyncio.run(runner.upload_completed_job(completed_job))
    receipt = json.loads((completed_job / "hub-upload.json").read_text())
    assert "every uploaded attempt" in receipt["error"]
    assert not receipt.get("leaderboard_verified_at")
    assert (completed_job / "passed/artifact.txt").exists()


def test_upload_keeps_failed_attempts_and_uses_private_yamaa_org(
    completed_job, monkeypatch, held
):
    uploader = pytest.importorskip("harbor.upload.uploader")
    runner = _load("run")
    calls = []

    class FakeUploader:
        async def upload_job(self, job_dir, **kwargs):
            assert (job_dir / "failed/result.json").is_file()
            calls.append((job_dir, kwargs))
            return SimpleNamespace(
                job_id=JOB_ID,
                n_trials_uploaded=2,
                n_trials_skipped=0,
                n_trials_failed=0,
            )

    monkeypatch.setattr(uploader, "Uploader", FakeUploader)
    assert asyncio.run(runner.upload_completed_job(completed_job))
    assert calls == [(completed_job, {"org": "yamaa", "visibility": "private"})]
    receipt = json.loads((completed_job / "hub-upload.json").read_text())
    assert receipt["status"] == "uploaded" and receipt["uploaded_trials"] == 2
    assert receipt["verified_at"] and receipt["local_cleanup"] == "completed"
    assert receipt["datasets"] == DATASETS and receipt["dataset_verified_at"]
    assert receipt["leaderboards"] and receipt["leaderboard_verified_at"]
    assert not (completed_job / "passed").exists()
    assert not (completed_job / "failed").exists()
    assert not (completed_job / "task-snapshots").exists()
    assert not (completed_job / ".harbor-upload").exists()
    assert not (completed_job / "job.log").exists()
    assert (completed_job / "result.json").is_file()
    assert (completed_job / "config.json").is_file()
    assert (completed_job / "notes.txt").read_text() == "unrelated user notes"
    # Repeating a successful upload after cleanup does not upload incomplete data.
    assert asyncio.run(runner.upload_completed_job(completed_job))
    assert len(calls) == 1


@pytest.mark.parametrize(
    "missing",
    [
        "job_archive",
        "job_finished",
        "planned_count",
        "trial",
        "trial_archive",
        "trial_id",
    ],
)
def test_cleanup_waits_for_remote_job_and_every_trial_archive(
    completed_job, monkeypatch, held, missing
):
    uploader = pytest.importorskip("harbor.upload.uploader")
    runner = _load("run")
    if missing == "job_archive":
        held["archived"] = False
    elif missing == "job_finished":
        held["finished_at"] = None
    elif missing == "planned_count":
        held["planned_trials"] = 3.0
    elif missing == "trial":
        del held["trials"][TRIAL_IDS[0]]
    elif missing == "trial_archive":
        held["trials"][TRIAL_IDS[0]] = False
    else:
        held["trials"] = {"different-trial": True, TRIAL_IDS[1]: True}

    class FakeUploader:
        async def upload_job(self, job_dir, **kwargs):
            return SimpleNamespace(
                job_id=JOB_ID,
                n_trials_uploaded=2,
                n_trials_skipped=0,
                n_trials_failed=0,
            )

    monkeypatch.setattr(uploader, "Uploader", FakeUploader)
    assert not asyncio.run(runner.upload_completed_job(completed_job))
    for name in ("passed", "failed", "task-snapshots", ".harbor-upload"):
        assert (completed_job / name).is_dir()
    receipt = json.loads((completed_job / "hub-upload.json").read_text())
    assert receipt["status"] == "failed" and not receipt.get("verified_at")


def test_cleanup_can_retry_without_uploading_or_rerunning_the_job(
    completed_job, monkeypatch, held, hub
):
    uploader = pytest.importorskip("harbor.upload.uploader")
    runner = _load("run")
    calls = []

    class FakeUploader:
        async def upload_job(self, job_dir, **kwargs):
            calls.append(job_dir)
            return SimpleNamespace(
                job_id=JOB_ID,
                n_trials_uploaded=2,
                n_trials_skipped=0,
                n_trials_failed=0,
            )

    remove_tree = runner.shutil.rmtree

    def refuse_cleanup(path):
        if path.name == "passed":
            raise OSError("directory is busy")
        remove_tree(path)

    monkeypatch.setattr(uploader, "Uploader", FakeUploader)
    monkeypatch.setattr(runner.shutil, "rmtree", refuse_cleanup)
    assert asyncio.run(runner.upload_completed_job(completed_job))
    receipt = json.loads((completed_job / "hub-upload.json").read_text())
    assert receipt["status"] == "uploaded" and receipt["local_cleanup"] == "failed"
    assert (completed_job / "passed/artifact.txt").is_file()
    assert not (completed_job / "failed").exists()
    uploaded_job = hub.uploaded_job

    async def unavailable(job_id):
        raise RuntimeError("Hub temporarily unavailable")

    monkeypatch.setattr(hub, "uploaded_job", unavailable)
    assert not asyncio.run(runner.upload_completed_job(completed_job))
    assert (completed_job / "passed/artifact.txt").is_file()
    monkeypatch.setattr(hub, "uploaded_job", uploaded_job)
    monkeypatch.setattr(runner.shutil, "rmtree", remove_tree)
    assert asyncio.run(runner.upload_completed_job(completed_job))
    assert len(calls) == 1
    assert not (completed_job / "passed").exists()
    assert (
        json.loads((completed_job / "hub-upload.json").read_text())["local_cleanup"]
        == "completed"
    )


def test_resume_sets_aside_only_attempts_the_named_errors_ended(tmp_path):
    runner = _load("run")
    job = tmp_path / "job"
    endings = {
        "passed": None,
        "timed-out": "AgentTimeoutError",
        "limited": "RateLimitError",
        "stopped": "CancelledError",
    }
    for name, error in endings.items():
        (job / name).mkdir(parents=True)
        info = error and {"exception_type": error}
        (job / name / "result.json").write_text(json.dumps({"exception_info": info}))
    moved = runner.set_aside(job, {"CancelledError", "RateLimitError"})
    assert [m["error"] for m in moved] == ["RateLimitError", "CancelledError"]
    # A failed attempt stays; a repeated one is kept beside the job.
    assert sorted(p.name for p in job.iterdir()) == ["passed", "timed-out"]
    assert sorted(p.name for p in (tmp_path / "job-set-aside").iterdir()) == sorted(
        m["trial"] for m in moved
    )


def test_resume_keeps_the_preserved_tasks_harbor_would_delete(tmp_path, monkeypatch):
    job_module = pytest.importorskip("harbor.job")
    runner = _load("run")
    job = tmp_path / "job"
    snapshot = job / "task-snapshots" / "one" / "task.toml"
    snapshot.parent.mkdir(parents=True)
    snapshot.write_text("preserved task")
    task = {"path": str(snapshot.parent)}
    config = {"jobs_dir": str(tmp_path), "job_name": "job", "tasks": [task]}

    async def create(parsed):
        assert snapshot.is_file()
        shutil.rmtree(job / "task-snapshots")
        return "opened"

    monkeypatch.setattr(job_module.Job, "create", create)
    opened = asyncio.run(runner.open_job(config, job))
    assert opened == ("opened", config, job)
    assert snapshot.read_text() == "preserved task"
    assert [p.name for p in tmp_path.iterdir()] == ["job"]


@pytest.mark.parametrize("agent", ["opencode-v2", "oracle", "nop"])
def test_runner_uploads_only_model_jobs_after_execution(tmp_path, monkeypatch, agent):
    job_module = pytest.importorskip("harbor.job")
    runner = _load("run")
    task = build.build_task(
        build.ROOT / "benchmarks/adam-adsl-age-group",
        tmp_path / "tasks",
        None,
        "test",
        "python",
    )
    calls = []

    class FakeJob:
        def add_hook(self, *args):
            pass

        async def run(self):
            calls.append("run")

    async def create(config):
        return FakeJob()

    async def upload(job_dir):
        assert calls == ["run"]
        calls.append("upload")
        return True

    monkeypatch.setattr(job_module.Job, "create", create)
    monkeypatch.setattr(runner, "upload_completed_job", upload)
    asyncio.run(
        runner.run(
            {
                "jobs_dir": str(tmp_path / "jobs"),
                "job_name": "test",
                "agents": [{"name": agent}],
                "tasks": [{"path": str(task)}],
            }
        )
    )
    assert calls == (["run", "upload"] if agent == "opencode-v2" else ["run"])


@pytest.mark.parametrize(
    "case", ["unfinished", "cancelled", "missing_trial", "oracle", "nop"]
)
def test_upload_rejects_incomplete_or_preflight_jobs(completed_job, monkeypatch, case):
    uploader = pytest.importorskip("harbor.upload.uploader")
    runner = _load("run")
    config = json.loads((completed_job / "config.json").read_text())
    result = json.loads((completed_job / "result.json").read_text())
    if case == "unfinished":
        result["finished_at"] = None
    elif case == "cancelled":
        result["stats"]["n_cancelled_trials"] = 1
    elif case == "missing_trial":
        shutil.rmtree(completed_job / "failed")
    else:
        config["agents"][0]["name"] = case
    (completed_job / "config.json").write_text(json.dumps(config))
    (completed_job / "result.json").write_text(json.dumps(result))

    def unexpected_upload():
        pytest.fail("an incomplete or preflight job reached Harbor Hub")

    monkeypatch.setattr(uploader, "Uploader", unexpected_upload)
    with pytest.raises(ValueError):
        asyncio.run(runner.upload_completed_job(completed_job))


@pytest.mark.parametrize("failure", ["partial", "network"])
@pytest.mark.parametrize("job_name", ["plain", "job with spaces", "job's results"])
def test_upload_failure_preserves_results_and_records_retry(
    completed_job, monkeypatch, capsys, failure, job_name
):
    uploader = pytest.importorskip("harbor.upload.uploader")
    runner = _load("run")
    completed_job = shutil.copytree(
        completed_job, completed_job.with_name(f"{completed_job.name}-{job_name}")
    )
    before = (completed_job / "result.json").read_bytes()

    class FakeUploader:
        async def upload_job(self, job_dir, **kwargs):
            if failure == "network":
                raise RuntimeError("network unavailable")
            return SimpleNamespace(
                job_id=JOB_ID,
                n_trials_uploaded=1,
                n_trials_skipped=0,
                n_trials_failed=1,
            )

    monkeypatch.setattr(uploader, "Uploader", FakeUploader)
    assert not asyncio.run(runner.upload_completed_job(completed_job))
    assert (completed_job / "result.json").read_bytes() == before
    receipt = json.loads((completed_job / "hub-upload.json").read_text())
    assert receipt["status"] == "failed" and receipt["error"]
    retry = next(
        line.removeprefix("Retry with: ")
        for line in capsys.readouterr().err.splitlines()
        if line.startswith("Retry with: ")
    )
    assert shlex.split(retry) == [
        "python",
        "-m",
        "evaluations.harbor.run",
        "--upload-only",
        str(completed_job),
    ]


@pytest.mark.parametrize("failure", ["publish", "link"])
def test_dataset_failures_preserve_local_results(
    completed_job, monkeypatch, hub, held, failure
):
    uploader = pytest.importorskip("harbor.upload.uploader")
    runner = _load("run")

    class FakeUploader:
        async def upload_job(self, job_dir, **kwargs):
            return SimpleNamespace(
                job_id=JOB_ID,
                n_trials_uploaded=2,
                n_trials_skipped=0,
                n_trials_failed=0,
            )

    async def unavailable(*args):
        raise RuntimeError("dataset association unavailable")

    monkeypatch.setattr(uploader, "Uploader", FakeUploader)
    method = "publish_job_datasets" if failure == "publish" else "confirm_job_datasets"
    monkeypatch.setattr(hub, method, unavailable)
    assert not asyncio.run(runner.upload_completed_job(completed_job))
    assert (completed_job / "passed/artifact.txt").is_file()
    receipt = json.loads((completed_job / "hub-upload.json").read_text())
    assert receipt["status"] == "failed" and not receipt.get("dataset_verified_at")

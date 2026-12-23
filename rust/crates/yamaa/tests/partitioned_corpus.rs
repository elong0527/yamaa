#![cfg(all(
    feature = "yaml",
    feature = "parquet",
    feature = "readstat",
    feature = "odm"
))]
//! Partitioned and streamed runs reproduce the benchmark corpus (#3697,
//! #4092): the whole-table results each benchmark states, independently
//! authored, in `expected/`.
//!
//! Every benchmark runs as its corpus readers run it (`tools/benchmark.py`).
//! Every build runs on an engine that divides its driver input into
//! one-record partitions, the division with the most partition boundaries,
//! four of them deriving at once (#4193). A Parquet file has no byte
//! guarantee (PARQUET-4, D305), so it reads back as the whole-table run's
//! file instead.
//!
//! Each benchmark runs again on an engine with key-bounded partitions over
//! its two leading declared keys (#3763), one partition deriving at a time:
//! so a partitioned run gives the benchmark's output on one thread and on four.
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use crate::support::scratch::Scratch;
use yamaa::{
    CancellationToken, ContextValue, Diagnostic, Engine, EngineOptions, Failure, FailureKind,
    HostLanguage, Partitions, SpecRequest, SubmissionOptions,
};
use yamaa_core::schema::{Document, DocumentNode};

/// Benchmarks that must divide: each derives only from its input's own
/// records, with no window, aggregate, lookup or project function.
const DIVIDED: [&str; 3] = [
    "adam-adsl-analysis-age",
    "schema-adsl-age-quality",
    "sdtm-dm-basic",
];

/// ADaM benchmarks that key-bounded partitions over their two leading
/// declared keys must admit: every window `group_by`, unqualified aggregate
/// `group_by`, grouped row template and qualified aggregate key names both
/// keys, every row comes from the driver input, and nothing else needs the
/// whole table. adam-adlb-lymphocytes is admitted but runs as one
/// partition: its `lb.csv` returns to LYM-001's CYCLE 1 DAY 1 records after
/// other subjects, so the input is not grouped by USUBJID and VISIT.
const KEY_BOUNDED: [&str; 30] = [
    "adam-adae-occurrence-flags",
    "adam-adae-serious-sequence",
    "adam-adae-severity-rank",
    "adam-adae-worst-severity",
    "adam-adce-worst-toxicity",
    "adam-adeg-derived-intervals",
    "adam-adeg-time-matched-baseline",
    "adam-adex-cumulative-dose",
    "adam-adex-dose-reduction",
    "adam-adfa-fever",
    "adam-adlb-closest-visit",
    "adam-adlb-lymphocytes",
    "adam-adlb-mean",
    "adam-adlb-ordered-sum",
    "adam-adlb-shift-criteria",
    "adam-adpc-blq-imputation",
    "adam-adpp-carryover-exclusion",
    "adam-adqs-multi-scale-scoring",
    "adam-adqs-subscale-score",
    "adam-adrs-confirmed-response",
    "adam-adsl-alive-date",
    "adam-adsl-dose-adjustment",
    "adam-adsl-new-therapy",
    "adam-adsl-period-dates",
    "adam-adtr-nadir",
    "adam-adtr-sum",
    "adam-advs-map",
    "adam-advs-orthostatic-criteria",
    "adam-advs-prior-result",
    "adam-clinsite-site-level",
];

/// Exposure unit validation includes EX records with no DM subject, so
/// key-bounded execution must refuse it and use the whole-table fallback.
const WHOLE_REQUIRED: [&str; 1] = ["adam-adex-uncollected"];

/// Benchmarks that read another input beside their driver input, which
/// key-bounded partitions over their two leading declared keys must admit
/// too (#4191): every other input is read only through lookups, each of the
/// input's records unchanged, so every partition reads it whole.
const LOOKUPS: [&str; 8] = [
    "adam-adlb-bds",
    "adam-advs-first-observed-carry",
    "negative-lookup-unmatched-key",
    "negative-source-require-match",
    "schema-lookup",
    "schema-lookup-intermediate-unique",
    "schema-lookup-nearest-date",
    "schema-lookup-source-range",
];

/// The benchmarks this test leaves out: exactly those whose project lists
/// function files. The engine here has no functions port to call them, and
/// the hosts, which do call them, run every build over key-bounded
/// partitions of up to 624,640 records (#3794), with no setting for smaller
/// ones, so a benchmark's input is one partition there.
const FUNCTIONS: [&str; 12] = [
    "adam-adsl-bmi",
    "adam-advs-percentiles",
    "negative-donor-function-unkept",
    "negative-function-contract",
    "negative-function-host-error",
    "negative-function-name-twice",
    "negative-function-non-finite-result",
    "negative-function-test-mismatch",
    "schema-functions",
    "schema-keys-record-reads",
    "schema-non-finite",
    "schema-window-key-records",
];

fn benchmarks() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../benchmarks")
}

fn yaml(path: &Path) -> Option<ContextValue> {
    fn value(document: &Document, node: usize) -> ContextValue {
        match &document.nodes()[node] {
            DocumentNode::Null => ContextValue::Null,
            DocumentNode::Boolean(value) => ContextValue::Bool(*value),
            DocumentNode::Integer(value) => value
                .parse()
                .map_or_else(|_| ContextValue::Wide(value.clone()), ContextValue::Int),
            DocumentNode::Float(value) => ContextValue::Float(*value),
            DocumentNode::Text(value) => ContextValue::Text(value.clone()),
            DocumentNode::Sequence(items) => {
                ContextValue::List(items.iter().map(|&item| value(document, item)).collect())
            }
            DocumentNode::Mapping(pairs) => ContextValue::Map(
                pairs
                    .iter()
                    .map(|&(key, item)| {
                        let key = match value(document, key) {
                            ContextValue::Text(key) => key,
                            key => key.to_json(),
                        };
                        (key, value(document, item))
                    })
                    .collect(),
            ),
        }
    }
    let bytes = std::fs::read(path).ok()?;
    let document = yamaa_adapters::yaml_decode::decode_yaml(&bytes)
        .ok()?
        .document;
    Some(value(&document, document.root()))
}

fn field<'a>(value: &'a ContextValue, key: &str) -> Option<&'a ContextValue> {
    match value {
        ContextValue::Map(fields) => fields.get(key),
        _ => None,
    }
}

fn text(value: Option<&ContextValue>) -> Option<String> {
    match value {
        Some(ContextValue::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

struct Entry {
    specification: String,
    project: Option<String>,
}

struct Define {
    project: String,
    section: String,
    created: String,
}

struct Case {
    path: PathBuf,
    name: String,
    entries: Vec<Entry>,
    define: Option<Define>,
}

impl Case {
    fn read(path: PathBuf) -> Self {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let metadata = yaml(&path.join("benchmark.yaml"))
            .unwrap_or_else(|| panic!("{name}: benchmark.yaml does not read"));
        let project = path
            .join("project.yaml")
            .is_file()
            .then(|| "project.yaml".to_owned());
        let listed = field(&metadata, "entries").and_then(|entries| field(entries, "python"));
        let entries = match listed {
            Some(ContextValue::List(calls)) => calls
                .iter()
                .map(|call| Entry {
                    specification: text(field(call, "specification"))
                        .unwrap_or_else(|| panic!("{name}: an entry names no specification")),
                    project: match field(call, "environment") {
                        None => project.clone(),
                        Some(ContextValue::Null) => None,
                        environment => Some(
                            text(environment)
                                .unwrap_or_else(|| panic!("{name}: an environment is a path")),
                        ),
                    },
                })
                .collect(),
            _ => {
                let specifications: Vec<String> = std::fs::read_dir(&path)
                    .unwrap()
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .filter(|file| file.starts_with("spec") && file.ends_with(".yaml"))
                    .collect();
                assert_eq!(
                    specifications.len(),
                    1,
                    "{name}: a benchmark without entries has one specification"
                );
                specifications
                    .into_iter()
                    .map(|specification| Entry {
                        specification,
                        project: project.clone(),
                    })
                    .collect()
            }
        };
        let define = field(&metadata, "define").map(|define| Define {
            project: text(field(define, "environment")).unwrap(),
            section: text(field(define, "standard")).unwrap(),
            created: text(field(define, "created")).unwrap(),
        });
        Self {
            path,
            name,
            entries,
            define,
        }
    }

    /// Whether a project file the benchmark reads lists function files, read
    /// as the conformance planner reads it: a file that cannot be read lists
    /// none.
    fn supplies_functions(&self) -> bool {
        self.entries
            .iter()
            .filter_map(|entry| entry.project.as_deref())
            .chain(self.define.as_ref().map(|define| define.project.as_str()))
            .filter_map(|project| yaml(&self.path.join(project)))
            .any(|project| match field(&project, "functions") {
                None | Some(ContextValue::Null | ContextValue::Bool(false)) => false,
                Some(ContextValue::List(items)) => !items.is_empty(),
                Some(ContextValue::Map(items)) => !items.is_empty(),
                Some(_) => true,
            })
    }

    fn stated_issue(&self) -> Option<ContextValue> {
        let error = self.path.join("expected/error.yaml");
        error
            .is_file()
            .then(|| yaml(&error).unwrap_or_else(|| panic!("{}: expected/error.yaml", self.name)))
    }

    /// Whether the comparison needs the whole-table run: a negative
    /// benchmark's issues, or a Parquet file's content.
    fn needs_whole_table(&self) -> bool {
        std::fs::read_dir(self.path.join("expected"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .any(|file| file == "error.yaml" || file.to_string_lossy().ends_with(".parquet"))
    }
}

fn cases() -> Vec<Case> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(benchmarks())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|case| case.join("benchmark.yaml").is_file())
        .collect();
    paths.sort();
    paths.into_iter().map(Case::read).collect()
}

/// Copy the benchmark into `to` without what it states as truth, keeping
/// its symbolic links; false where this platform cannot make one.
fn stage(from: &Path, to: &Path) -> bool {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let target = to.join(&name);
        let kind = entry.file_type().unwrap();
        if kind.is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(std::fs::read_link(entry.path()).unwrap(), &target).unwrap();
            #[cfg(not(unix))]
            return false;
        } else if kind.is_dir() {
            if name == "expected" {
                continue;
            }
            std::fs::create_dir_all(&target).unwrap();
            if !stage(&entry.path(), &target) {
                return false;
            }
        } else if name != "README.md" && name != "benchmark.yaml" {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
    true
}

fn engine(partitions: Option<Partitions>) -> Engine {
    let options = EngineOptions::new(HostLanguage::Python, "yamaa".into(), "0".into());
    Engine::new(match partitions {
        Some(partitions) => options.with_partitions(partitions),
        None => options,
    })
}

struct Staged {
    specification: String,
    project: Option<String>,
}

impl Staged {
    fn new(staged: &Path, entry: &Entry) -> Self {
        let path = |file: &str| staged.join(file).to_str().unwrap().to_owned();
        Self {
            specification: path(&entry.specification),
            project: entry.project.as_deref().map(path),
        }
    }
}

fn request<'a>(
    engine: &'a Engine,
    entry: &'a Staged,
    token: &'a CancellationToken,
) -> SpecRequest<'a> {
    let request = engine.spec(&entry.specification).cancel_with(token);
    match &entry.project {
        Some(project) => request.project(project),
        None => request,
    }
}

/// What differs between `run` and the same specification read as a stream
/// on an engine with one-record partitions: its batches hold the output's
/// records one each, or, for an output with no record, are the output's
/// one empty batch, as the whole table is.
fn stream_problems(run: &yamaa::Run, streamed: yamaa::Streamed) -> Vec<String> {
    let mut problems = Vec::new();
    match run.output() {
        Some(table) => {
            if streamed.schema() != Some(table.schema()) {
                problems.push("the stream's schema differs from the output's".into());
            }
            let rows = match table.rows() {
                0 => table.batches().to_vec(),
                _ => table
                    .batches()
                    .iter()
                    .flat_map(|batch| (0..batch.num_rows()).map(|row| batch.slice(row, 1)))
                    .collect::<Vec<_>>(),
            };
            match streamed.reader().collect::<Result<Vec<_>, _>>() {
                Ok(batches) if batches == rows => {}
                Ok(_) => problems.push("streamed records differ from the output's".into()),
                Err(error) => problems.push(format!("stream ended with {error}")),
            }
        }
        None => match streamed.reader().next() {
            Some(Err(Failure {
                kind: FailureKind::Rejected,
                diagnostics,
                ..
            })) if diagnostics == run.diagnostics() => {}
            other => problems.push(format!("stream did not end with the issues: {other:?}")),
        },
    }
    match streamed.run() {
        Ok(streamed) if streamed.diagnostics() == run.diagnostics() => {}
        Ok(_) => problems.push("the streamed run's issues differ".into()),
        Err(error) => problems.push(format!("no streamed run: {error}")),
    }
    problems
}

/// A run of `entry` on an engine with `partitions`, run again with the
/// whole-table fallback when a step that needs the whole table refuses it:
/// the run, the partitions it ran on, and whether the partitions admitted it.
fn partitioned_run(
    entry: &Staged,
    partitions: Partitions,
    token: &CancellationToken,
) -> (yamaa::Run, Partitions, bool) {
    let run = request(&engine(Some(partitions)), entry, token)
        .run()
        .unwrap();
    let refused = run.diagnostics().first().is_some_and(|issue| {
        issue.code.as_str() == "engine_rejected"
            && issue
                .context
                .to_json()
                .contains(r#""code":"partition_global""#)
    });
    if !refused {
        return (run, partitions, true);
    }
    let partitions = partitions.with_whole_table_fallback();
    let run = request(&engine(Some(partitions)), entry, token)
        .run()
        .unwrap();
    (run, partitions, false)
}

/// One engine's builds of a case, entry by entry, then its submission, in a
/// staged copy of its own, so each build and the submission read only the
/// artifacts this chain saved.
struct Chain {
    staged: Scratch,
    partitions: Option<Partitions>,
    issues: Vec<Vec<Diagnostic>>,
    saved: BTreeMap<String, Vec<u8>>,
    admitted: bool,
    problems: Vec<String>,
}

impl Chain {
    fn new(case: &Case, partitions: Option<Partitions>) -> Option<Self> {
        let staged = Scratch::new("partitioned-corpus");
        stage(&case.path, &staged).then(|| Self {
            staged,
            partitions,
            issues: Vec::new(),
            saved: BTreeMap::new(),
            admitted: true,
            problems: Vec::new(),
        })
    }

    fn build(
        &mut self,
        entry: &Entry,
        token: &CancellationToken,
    ) -> (yamaa::Run, Staged, Option<Partitions>) {
        let entry = Staged::new(&self.staged, entry);
        match self.partitions {
            Some(partitions) => {
                let (run, partitions, admitted) = partitioned_run(&entry, partitions, token);
                self.admitted &= admitted;
                (run, entry, Some(partitions))
            }
            None => {
                let run = request(&engine(None), &entry, token).run().unwrap();
                (run, entry, None)
            }
        }
    }

    /// The issues as values, the chain's staged path written `<staged>`
    /// wherever a location, message or context holds it, so chains staged
    /// apart compare. An issue spells the path with forward slashes, which
    /// on Windows is not the staged path's own spelling.
    fn issue_values(&self) -> Vec<Vec<ContextValue>> {
        fn unstaged(value: ContextValue, staged: &str) -> ContextValue {
            match value {
                ContextValue::Text(text) => ContextValue::Text(
                    crate::support::scratch::replace_scratch_root(text, staged, "<staged>"),
                ),
                ContextValue::List(items) => ContextValue::List(
                    items
                        .into_iter()
                        .map(|item| unstaged(item, staged))
                        .collect(),
                ),
                ContextValue::Map(fields) => ContextValue::Map(
                    fields
                        .into_iter()
                        .map(|(key, item)| (key, unstaged(item, staged)))
                        .collect(),
                ),
                other => other,
            }
        }
        let staged = self.staged.to_str().unwrap();
        self.issues
            .iter()
            .map(|issues| {
                issues
                    .iter()
                    .map(|issue| unstaged(issue.to_value(), staged))
                    .collect()
            })
            .collect()
    }

    fn keep(&mut self, mut run: yamaa::Run, token: &CancellationToken) {
        self.issues.push(run.diagnostics());
        if run.output().is_some() {
            self.save(run.save(token));
        }
    }

    fn save(&mut self, saved: Result<Vec<String>, Failure>) {
        match saved {
            Ok(paths) => {
                for path in paths {
                    let bytes = std::fs::read(&path).unwrap();
                    let name = Path::new(&path).file_name().unwrap();
                    self.saved
                        .insert(name.to_string_lossy().into_owned(), bytes);
                }
            }
            Err(failure) => self
                .problems
                .push(format!("save refused: {}", failure.message)),
        }
    }

    fn submit(&mut self, define: &Define, token: &CancellationToken) {
        let project = self.staged.join(&define.project);
        let options = SubmissionOptions::new(yamaa::VERSION).with_created(define.created.as_str());
        let submission = engine(self.partitions)
            .project(project.to_str().unwrap())
            .section(&define.section)
            .cancel_with(token)
            .submission(&options);
        let issues = match submission {
            Ok(mut submission) => {
                let issues = submission.diagnostics();
                if issues.is_empty() {
                    self.save(submission.save(token));
                }
                issues
            }
            Err(failure) => failure.diagnostics,
        };
        self.issues.push(issues);
    }
}

/// A case's chains, each in its own staged copy: on one-record partitions,
/// whose problems hold what each build's stream showed, on key-bounded
/// partitions, and over the whole table when the comparison needs it.
struct Chains {
    one: Chain,
    keyed: Chain,
    whole: Option<Chain>,
}

/// In each chain, every entry's run, and its stream, comes before its save
/// writes its files.
fn reproduce(case: &Case, token: &CancellationToken) -> Option<Chains> {
    let one = Partitions::new(NonZeroUsize::MIN).with_threads(NonZeroUsize::new(4).unwrap());
    let keyed = Partitions::by_keys(NonZeroUsize::new(2).unwrap(), NonZeroUsize::MIN)
        .with_threads(NonZeroUsize::MIN);
    let mut chains = Chains {
        one: Chain::new(case, Some(one))?,
        keyed: Chain::new(case, Some(keyed))?,
        whole: match case.needs_whole_table() {
            true => Some(Chain::new(case, None)?),
            false => None,
        },
    };
    let Chains { one, keyed, whole } = &mut chains;
    for entry in &case.entries {
        let (run, staged, partitions) = one.build(entry, token);
        let streamed = request(&engine(partitions), &staged, token)
            .stream()
            .unwrap();
        one.problems.extend(stream_problems(&run, streamed));
        one.keep(run, token);
        for chain in [&mut *keyed].into_iter().chain(whole.as_mut()) {
            let (run, ..) = chain.build(entry, token);
            chain.keep(run, token);
        }
    }
    if let Some(define) = &case.define {
        for chain in [one, keyed].into_iter().chain(whole.as_mut()) {
            chain.submit(define, token);
        }
    }
    Some(chains)
}

fn states(stated: &ContextValue, reported: &ContextValue) -> bool {
    match (stated, reported) {
        (ContextValue::Map(stated), ContextValue::Map(reported)) => {
            stated.iter().all(|(key, stated)| {
                reported
                    .get(key)
                    .is_some_and(|reported| states(stated, reported))
            })
        }
        (ContextValue::Map(_), _) => false,
        _ => stated == reported,
    }
}

/// A negative benchmark without a submission states its issue alone: its
/// builds save nothing, and, as for its corpus readers, no other expected
/// file is compared.
fn problems(case: &Case, chain: &Chain, whole: Option<&Chain>) -> Vec<String> {
    let mut problems = chain.problems.clone();
    let first = chain.issues.iter().flatten().next();
    let stated = case.stated_issue();
    let compared = stated.is_none() || case.define.is_some();
    match stated {
        Some(stated) => {
            if !first.is_some_and(|first| states(&stated, &first.to_value())) {
                let first = first.map(Diagnostic::to_value);
                problems.push(format!("first issue {first:?}, stated {stated:?}"));
            }
            if whole.is_some_and(|whole| whole.issue_values() != chain.issue_values()) {
                problems.push("issues differ from the whole-table run's".into());
            }
        }
        None => problems
            .extend(first.map(|first| format!("an issue where none is stated: {}", first.text()))),
    }
    let mut unstated: BTreeSet<&String> = chain.saved.keys().collect();
    for file in std::fs::read_dir(case.path.join("expected")).unwrap() {
        let file = file.unwrap().path();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        if name == "error.yaml" || !compared {
            continue;
        }
        unstated.remove(&name);
        let same = if name.ends_with(".parquet") {
            let values = |saved: Option<&Vec<u8>>| {
                saved.and_then(|bytes| crate::support::parquet_values(bytes))
            };
            let expected = values(whole.and_then(|whole| whole.saved.get(&name)));
            expected.is_some() && values(chain.saved.get(&name)) == expected
        } else {
            chain.saved.get(&name) == Some(&std::fs::read(&file).unwrap())
        };
        if !same {
            problems.push(format!("{name} differs from what the benchmark states"));
        }
    }
    problems.extend(
        unstated
            .into_iter()
            .map(|name| format!("{name} was saved, which the benchmark does not state")),
    );
    problems
}

#[test]
fn partitioned_and_streamed_runs_reproduce_every_benchmark_without_project_functions() {
    let token = CancellationToken::new();
    let mut mismatched = BTreeMap::new();
    let mut exempt = Vec::new();
    let mut divided = Vec::new();
    let mut key_admitted = Vec::new();
    let mut whole_required = Vec::new();
    for case in cases() {
        if case.supplies_functions() {
            exempt.push(case.name);
            continue;
        }
        let Some(Chains { one, keyed, whole }) = reproduce(&case, &token) else {
            continue;
        };
        if WHOLE_REQUIRED.contains(&case.name.as_str()) {
            whole_required.push(case.name.clone());
            assert!(
                !keyed.admitted,
                "{} requires whole-table validation",
                case.name
            );
        }
        // One-record partitions divide every run they admit over more than
        // one record.
        if one.admitted {
            divided.push(case.name.clone());
        }
        if keyed.admitted {
            key_admitted.push(case.name.clone());
        }
        let mut found = problems(&case, &one, whole.as_ref());
        found.extend(
            problems(&case, &keyed, whole.as_ref())
                .into_iter()
                .map(|problem| format!("key-bounded partitions: {problem}")),
        );
        if !found.is_empty() {
            mismatched.insert(case.name, found);
        }
    }
    assert_eq!(
        exempt, FUNCTIONS,
        "the benchmarks whose projects supply project functions"
    );
    assert!(mismatched.is_empty(), "{mismatched:#?}");
    assert_eq!(
        whole_required, WHOLE_REQUIRED,
        "whole-table cases are exercised"
    );
    for name in DIVIDED {
        assert!(divided.iter().any(|case| case == name), "{name} divides");
    }
    let not_admitted: Vec<&str> = KEY_BOUNDED
        .into_iter()
        .chain(LOOKUPS)
        .filter(|name| !key_admitted.iter().any(|case| case == name))
        .collect();
    assert!(
        not_admitted.is_empty(),
        "not admitted under key-bounded partitions: {not_admitted:?}"
    );
}

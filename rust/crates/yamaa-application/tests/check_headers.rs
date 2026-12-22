//! The static check with its inputs' headers read, over the benchmarks. Its
//! findings are cases of `fixtures/diagnostics/check_headers.json`.
//!
//! Seam: the whole corpus, whose inputs are of every profile, which no case
//! of that file states.
#![cfg(all(
    feature = "yaml",
    feature = "parquet",
    feature = "readstat",
    feature = "odm"
))]
use crate::support::{benchmarks, diagnostic::form};
use std::sync::{Arc, Mutex};
use yamaa_adapters::host_resources::{
    Failure, Kind, MemoryResolver, Operation, Reply, Request as Asked, Resolver,
};
use yamaa_application::file_application::check_located;
use yamaa_core::{domain_entry::Request, project_function::Language};

/// What an input's header says is what its build reads, so of a benchmark that
/// builds a check with the headers read reports nothing more than one without
/// them, and it leaves no field unverified. (What either reports is of a
/// project's environment or submission, which this build does not use.)
#[test]
fn a_benchmark_that_builds_checks_with_its_headers_read_and_no_field_unverified() {
    let cases = benchmarks::all()
        .into_iter()
        .filter(|case| !case.join("expected/error.yaml").is_file())
        .filter(|case| case.join("spec.yaml").is_file())
        .map(|case| case.to_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert!(cases.len() > 300, "{} benchmarks build", cases.len());
    let taken = form::in_parallel(&cases, String::as_str, |case| {
        let specification = format!("{case}/spec.yaml");
        let project = format!("{case}/project.yaml");
        let check = |headers| {
            let environment = std::path::Path::new(&project).is_file();
            check_located(
                Some(Language::Python),
                Request {
                    specification: &specification,
                    environment: environment.then_some(&project),
                },
                headers,
                None,
            )
        };
        let (read, declared) = (check(true), check(false));
        assert_eq!(read.issues, declared.issues, "{case}");
        assert_eq!(read.unverified, [], "{case}");
        declared.unverified.len()
    });
    // Without them, most of the benchmarks take fields on trust.
    assert!(taken.iter().filter(|&&fields| fields > 0).count() > 300);
}

/// A resolver whose input file loses its field `SEX` once it is read.
struct Rewritten {
    store: MemoryResolver,
    read: Mutex<Vec<String>>,
}
impl Resolver for Rewritten {
    fn request(&self, request: Asked<'_>) -> Result<Reply, Failure> {
        let written = request.written.to_owned();
        let read = (request.operation, request.kind) == (Operation::Capture, Kind::Input);
        let reply = self.store.request(request)?;
        if read {
            self.read.lock().unwrap().push(written);
            for name in ["dm.csv", "copy.csv"] {
                let bytes = Arc::from(&b"USUBJID\nS1\n"[..]);
                self.store.insert("/spec.yaml", name, "dm:1", bytes);
            }
        }
        Ok(reply)
    }
}

/// FILE-9: the inputs that reach one file, by one name or by two, observe one
/// reading of it. Each reads `SEX`, which only the first reading holds.
///
/// Seam: a file rewritten while a check runs, which no case's files state.
#[test]
fn inputs_that_reach_one_file_observe_one_reading_of_its_header() {
    let store = MemoryResolver::default();
    let insert = |declaring: &str, name: &str, reference: &str, text: &str| {
        store.insert(declaring, name, reference, Arc::from(text.as_bytes()));
    };
    insert(
        "/",
        "spec.yaml",
        "spec:1",
        "yamaa: '1.0'\ntype: spec\ndomain: TEST\nbase: DM\nkeys: [ID]\ninput: {DM: dm.csv, SAME: dm.csv, LINK: copy.csv}\noutput: {path: output.csv, columns: [ID, V, W, X]}\nintermediates:\n  - {id: A, dataset: SAME, key: {USUBJID: DM.USUBJID}}\n  - {id: B, dataset: LINK, key: {USUBJID: DM.USUBJID}}\ncolumns:\n  - {name: ID, type: str, derivation: DM.USUBJID}\n  - {name: V, type: str, derivation: DM.SEX}\n  - {name: W, type: str, derivation: A.SEX}\n  - {name: X, type: str, derivation: B.SEX}\n",
    );
    for name in ["dm.csv", "copy.csv"] {
        insert("/spec.yaml", name, "dm:1", "USUBJID,SEX\nS1,F\n");
    }
    let resolver = Arc::new(Rewritten {
        store,
        read: Mutex::default(),
    });
    let checked = check_located(
        Some(Language::Python),
        Request {
            specification: "spec.yaml",
            environment: None,
        },
        true,
        Some(Arc::clone(&resolver) as _),
    );
    assert_eq!((checked.issues, checked.unverified), (vec![], vec![]));
    assert_eq!(*resolver.read.lock().unwrap(), ["dm.csv"]);
}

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

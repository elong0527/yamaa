//! The engine's application layer: the use cases that prepare, bind, execute
//! and publish over the ports of `yamaa-core`, through the readers, writers
//! and resolvers of `yamaa-adapters`. The facade is its one caller.
#![deny(unsafe_code)]

#[cfg(all(test, feature = "yaml"))]
pub(crate) use yamaa_adapters::canonical_path;
pub(crate) use yamaa_adapters::{
    callback, column_table, csv_artifact, csv_source, dataset_result, decoder, document,
    file_configuration, file_publication, file_resolver, file_resources, host_resources, json,
    json_wire, parquet_artifact, parquet_source, project_diagnostic_projection, project_lock,
    project_source, public_table, publisher, report_storage, resource_diagnostics, shipped_schema,
    source_decoding, source_diagnostics, specification_diagnostics, specification_source,
    submission_json, submission_xml, submission_xpt, yaml_decode,
};

pub mod application_measurements;
mod source_profile_inspection;
pub mod specification_run;

pub mod run_report;
pub mod specification_check;
pub mod specification_report;

mod changed_metadata;
pub mod file_application;
pub mod file_define;
pub mod file_entry;
mod file_inventory;
pub mod file_preparation;
pub mod file_project;
pub mod file_workflow;
mod input_headers;
pub mod issue_location;
pub mod publication;
pub mod resolved_artifact;
pub mod table_artifact;

pub mod project_lock_diagnostics;

pub mod project_environment_diagnostics;

pub mod project_attempt;
pub mod project_report;

pub mod project_function_diagnostics;

pub mod project_codelist_diagnostics;

pub mod project_activation_diagnostics;

pub mod project_activation_observations;

pub mod project_application;
pub mod project_scope;

mod report_scalar;

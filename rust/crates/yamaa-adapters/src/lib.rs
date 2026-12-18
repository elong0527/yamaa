//! The engine's infrastructure adapters: what reads and writes bytes, files
//! and host objects behind the ports of `yamaa-core`. Nothing here
//! orchestrates a run.
#![deny(unsafe_code)]
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_file;

#[cfg(feature = "arrow")]
pub mod arrow_bridge;
pub mod column_table;
pub mod columns;
pub mod epoch;
pub mod json_wire;
pub mod public_table;
pub mod report_storage;
mod storage_api;
pub mod submission_json;
pub mod submission_xml;
pub mod submission_xpt;

pub mod lint;
pub mod style_values;
pub mod yaml_decode;
#[cfg(feature = "yaml")]
mod yaml_source;

pub mod csv_artifact;
pub mod csv_source;
pub mod dataset_json_source;
pub mod decoder;
pub mod odm_xml;
pub mod parquet_artifact;
pub mod parquet_source;
pub mod sas_source;

pub mod document;
pub mod shipped_schema;
pub mod specification_source;

pub mod source_decoding;

pub mod resource_diagnostics;
pub mod source_diagnostics;
mod source_ordinal;
pub mod specification_diagnostics;

pub mod typed_csv;

pub mod canonical_path;
pub mod file_configuration;
mod file_metadata;
pub mod file_publication;
pub mod file_resolver;
pub mod file_resources;
pub mod host_resources;
pub mod publisher;

pub mod project_source;

pub mod project_lock;
mod python_packaging;

pub mod project_diagnostic_projection;

pub mod callback;
pub mod dataset_result;
mod execution_diagnostics;
mod schema_outcomes;
mod yaml_diagnostics;

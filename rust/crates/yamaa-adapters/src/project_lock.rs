//! Bounded packaging-lock syntax at the host adapter boundary, never core planning.
//! R hosts can inspect renv JSON without adding an R JSON runtime dependency,
//! and Python hosts have their uv lock verified here without `packaging`.
use crate::json_wire::{self, Refusal};
use crate::python_packaging::{canonical_name, marker, version};
use crate::yaml_decode::{DecodeFailure, SourcePosition};
use std::collections::{BTreeMap, BTreeSet};
use yamaa_core::json::Value;

pub use yamaa_core::diagnostic::{LockFinding as Finding, LockReason as Reason};
#[derive(Debug)]
pub enum Error {
    Limit(yamaa_core::limits::LimitExceeded),
    Json(serde_json::Error),
    /// JSON that no decoded document admits: a member name repeated in one
    /// object (`InvalidYaml`, at the repeated name) or nesting beyond the
    /// shared document depth (`Limit`).
    Document(DecodeFailure),
    Shape(&'static str),
}
#[derive(Debug, PartialEq, Eq)]
pub struct RenvLock {
    pub runtime_version: String,
    pub packages: BTreeMap<String, String>,
}
fn text(value: Option<&Value>, field: &'static str) -> Result<String, Error> {
    let Some(Value::String(text)) = value else {
        return Err(Error::Shape(field));
    };
    if text.is_empty() || text.contains('\0') {
        return Err(Error::Shape(field));
    }
    Ok(text.clone())
}
/// Read an renv lock: RFC 8259 JSON in any UTF-8 text, as `renv` writes
/// it, under the bounds of every decoded document (unique member names, the
/// shared depth and specification size), without an object whose first
/// member name is serde_json's `$serde_json::private::RawValue`
/// (`json_wire::decode`). No YAML admission (SPEC-8) applies.
pub fn decode_renv(bytes: &[u8]) -> Result<RenvLock, Error> {
    yamaa_core::limits::Limits::spec_bytes(bytes.len()).map_err(Error::Limit)?;
    let root = json_wire::decode_unique(bytes).map_err(|refusal| match refusal {
        Refusal::Json(error) => Error::Json(error),
        Refusal::Repeated { offset, name } => Error::Document(DecodeFailure::InvalidYaml {
            position: SourcePosition::of(bytes, offset),
            reason: format!(
                "found duplicate key {}",
                json_wire::encode(&Value::String(name))
            ),
        }),
        Refusal::Depth(limit) => Error::Document(DecodeFailure::Limit(limit)),
    })?;
    let runtime = root
        .get("R")
        .and_then(|value| value.as_object())
        .ok_or(Error::Shape("R"))?;
    let runtime_version = text(runtime.get("Version"), "R.Version")?;
    let packages = root
        .get("Packages")
        .and_then(|value| value.as_object())
        .ok_or(Error::Shape("Packages"))?;
    let mut result = BTreeMap::new();
    for (name, record) in packages {
        if name.is_empty() || name.contains('\0') {
            return Err(Error::Shape("package name"));
        }
        let record = record.as_object().ok_or(Error::Shape("package record"))?;
        if let Some(package) = record.get("Package") {
            if text(Some(package), "Package")? != *name {
                return Err(Error::Shape("Package identity"));
            }
        }
        result.insert(name.clone(), text(record.get("Version"), "Version")?);
    }
    Ok(RenvLock {
        runtime_version,
        packages: result,
    })
}

/// Static lock-format classification from held bytes. Installed-version and
/// target-marker selection remain activation-time packaging responsibilities.
pub fn kind(bytes: &[u8]) -> Result<yamaa_core::project_environment::LockKind, Error> {
    use yamaa_core::project_environment::LockKind;
    yamaa_core::limits::Limits::spec_bytes(bytes.len()).map_err(Error::Limit)?;
    if bytes.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{') {
        decode_renv(bytes)?;
        return Ok(LockKind::Renv);
    }
    let source = std::str::from_utf8(bytes).map_err(|_| Error::Shape("lock UTF-8"))?;
    let root = parse_toml(source).ok_or(Error::Shape("uv TOML"))?;
    if root.get("version").and_then(toml::Value::as_integer) != Some(1) {
        return Err(Error::Shape("uv version"));
    }
    let packages = root
        .get("package")
        .and_then(toml::Value::as_array)
        .ok_or(Error::Shape("uv package array"))?;
    for package in packages {
        let package = package
            .as_table()
            .ok_or(Error::Shape("uv package record"))?;
        for key in ["name", "version"] {
            // uv may omit an unresolved dynamic version. Activation checks
            // versions only for yamaa and packages selected by called functions.
            if key == "version" && !package.contains_key(key) {
                continue;
            }
            let value = package
                .get(key)
                .and_then(toml::Value::as_str)
                .ok_or(Error::Shape("uv package identity"))?;
            if value.is_empty() || value.contains('\0') {
                return Err(Error::Shape("uv package identity"));
            }
        }
    }
    Ok(LockKind::Uv)
}

/// What a Python host observes of its installation for uv lock verification.
/// The engine reads the lock and compares versions; the host only reports.
pub trait PythonInstallation {
    type Error;
    /// The installed distributions that provide each of the top-level
    /// `modules`, by module. A module that no distribution provides may be
    /// absent or have no distributions.
    fn providers(
        &mut self,
        modules: &[String],
    ) -> Result<BTreeMap<String, Vec<String>>, Self::Error>;
    /// Whether `module` belongs to the interpreter's standard library.
    fn standard_library(&mut self, module: &str) -> Result<bool, Self::Error>;
    /// The installed version of the distribution with the normalized name
    /// `distribution`.
    fn version(&mut self, distribution: &str) -> Result<Installed, Self::Error>;
    /// The marker environment: PEP 508's values, read from `sys`, `platform`
    /// and `os`.
    fn environment(&mut self) -> Result<BTreeMap<String, String>, Self::Error>;
    /// The interpreter's limit on the digits of an integer converted from
    /// text (`sys.get_int_max_str_digits()`), `None` when it is turned off.
    fn integer_digits(&mut self) -> Result<Option<usize>, Self::Error>;
}

/// An installed distribution's version, as its metadata records it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    /// No distribution of that name is installed.
    Missing,
    /// The version text that its metadata records.
    Version(String),
    /// Its metadata records no version text.
    Unreadable,
}

/// CPython's default limit on the digits of an integer converted from text
/// (`sys.int_info.default_max_str_digits`).
pub const VERSION_DIGITS: usize = version::DIGITS;

/// Why uv lock verification refused instead of reporting findings.
#[derive(Debug, PartialEq, Eq)]
pub enum UvFailure<E> {
    /// The lock is no uv lock that verification can read; the field says
    /// which part.
    Lock(&'static str),
    /// The host reported an installed distribution whose name is no valid
    /// distribution name.
    Distribution,
    /// A version that verification read has a number of `digits` digits,
    /// more than the interpreter's integer `limit`, so `packaging` refused to
    /// convert it; `origin` says where the version was written.
    Digits {
        origin: &'static str,
        digits: usize,
        limit: usize,
    },
    /// A host observation failed.
    Host(E),
}

/// The interpreter's integer limit as it is now. `packaging` converted each
/// number under the limit of that moment, which a host observation made
/// before it may have changed, so the limit is read for each conversion that
/// needs it: one of a number of more than `version::THRESHOLD` digits, below
/// which CPython converts whatever its limit.
fn read_limit<H: PythonInstallation>(host: &mut H) -> Result<version::Limit, UvFailure<H::Error>> {
    Ok(version::Limit::Read(
        host.integer_digits().map_err(UvFailure::Host)?,
    ))
}

/// Read a version under the interpreter's integer limit, asking the host for
/// the limit when a number of the version needs it, so the refusal is never
/// `Refusal::Unread`. A version that is no version, or whose number the limit
/// refuses, is the caller's to judge.
fn read_version<H: PythonInstallation>(
    text: &str,
    host: &mut H,
) -> Result<Result<version::Version, version::Refusal>, UvFailure<H::Error>> {
    match version::version(text, version::Limit::Unread) {
        Err(version::Refusal::Unread) => Ok(version::version(text, read_limit(host)?)),
        read => Ok(read),
    }
}

/// Print a locked version as a finding names it, as `packaging` did: it
/// converted each number back to text under the interpreter's limit of that
/// moment, which a host observation since the version was read may have
/// lowered. The limit is asked for only when a number needs it.
fn print_version<H: PythonInstallation>(
    locked: &version::Version,
    host: &mut H,
) -> Result<String, UvFailure<H::Error>> {
    let printed = match version::printed(locked, version::Limit::Unread) {
        Err(version::Refusal::Unread) => version::printed(locked, read_limit(host)?),
        printed => printed,
    };
    printed.map_err(|refusal| match refusal {
        version::Refusal::Digits { digits, limit } => UvFailure::Digits {
            origin: "uv package version",
            digits,
            limit,
        },
        version::Refusal::Invalid | version::Refusal::Unread => {
            UvFailure::Lock("uv package version")
        }
    })
}

/// The longest run of `=` bytes, or of `+` and `-` bytes, that a lock may
/// hold: the toml parser's own nesting bound, beyond which it refuses nested
/// arrays and inline tables as invalid TOML.
const TOML_RUN: usize = 80;

/// Parse a lock's TOML, or `None` when it is no TOML the reader admits.
/// toml_parser 1.0, the newest that the workspace's minimum Rust builds,
/// recurses once for each extra `=` token of a run and once for each
/// redundant sign of a number, so a long run overflows the stack; 1.1.1 reads
/// both in a loop but needs Rust 1.85. Until the minimum Rust moves, a run
/// longer than the parser's nesting bound is refused before the parser sees
/// it, as deeper nesting is (#5182). The count also covers runs inside
/// strings and comments, which no uv lock writes at that length.
fn parse_toml(source: &str) -> Option<toml::Table> {
    let mut run = 0;
    let mut previous = 0;
    for &byte in source.as_bytes() {
        run = match (previous, byte) {
            (b'=', b'=') | (b'+' | b'-', b'+' | b'-') => run + 1,
            (_, b'=' | b'+' | b'-') => 1,
            _ => 0,
        };
        if run > TOML_RUN {
            return None;
        }
        previous = byte;
    }
    source.parse().ok()
}

fn read_uv(bytes: &[u8]) -> Result<toml::Table, &'static str> {
    yamaa_core::limits::Limits::spec_bytes(bytes.len()).map_err(|_| "lock size")?;
    let source = std::str::from_utf8(bytes).map_err(|_| "lock UTF-8")?;
    let root = parse_toml(source).ok_or("uv TOML")?;
    if root.get("version").and_then(toml::Value::as_integer) != Some(1) {
        return Err("uv version");
    }
    if !root.get("package").is_some_and(toml::Value::is_array) {
        return Err("uv package array");
    }
    Ok(root)
}

/// Whether a package record applies to this interpreter: it has no
/// `resolution-markers`, or one of them holds. Every marker is evaluated, and
/// the host's marker environment is read once, when the first is. A marker
/// whose version comparison needs the interpreter's integer limit is
/// evaluated again under the limit as it is then.
fn selected<H: PythonInstallation>(
    record: &toml::Table,
    environment: &mut Option<marker::Environment>,
    host: &mut H,
) -> Result<bool, UvFailure<H::Error>> {
    const MARKERS: &str = "uv resolution-markers";
    let Some(markers) = record.get("resolution-markers") else {
        return Ok(true);
    };
    let markers = markers
        .as_array()
        .filter(|markers| !markers.is_empty())
        .ok_or(UvFailure::Lock(MARKERS))?;
    let mut any = false;
    for text in markers {
        let text = text.as_str().ok_or(UvFailure::Lock(MARKERS))?;
        let parsed = marker::parse(text).map_err(|_| UvFailure::Lock(MARKERS))?;
        if environment.is_none() {
            *environment = Some(marker::Environment::new(
                host.environment().map_err(UvFailure::Host)?,
            ));
        }
        let environment = environment.as_ref().expect("read above");
        let mut evaluated = parsed.evaluate(environment, version::Limit::Unread);
        if evaluated == Err(marker::Failure::Unread) {
            evaluated = parsed.evaluate(environment, read_limit(host)?);
        }
        any |= evaluated.map_err(|failure| match failure {
            marker::Failure::Digits { digits, limit } => UvFailure::Digits {
                origin: MARKERS,
                digits,
                limit,
            },
            marker::Failure::Invalid | marker::Failure::Unread => UvFailure::Lock(MARKERS),
        })?;
    }
    Ok(any)
}

/// Verify a uv lock for the called Python functions (FUNC-3): yamaa and each
/// distribution that provides a call's top-level module must be installed at
/// the one version the lock selects for this interpreter. A module that no
/// distribution provides is exempt when it belongs to the standard library.
///
/// Findings come first for each call's module that no distribution provides,
/// then for each needed distribution in the order of its normalized name. The
/// host is asked in that order too: for the providers once, after the lock's
/// syntax is read; for the marker environment at most once, when the first
/// marker is evaluated; for the interpreter's integer limit each time a
/// version it converts has a number of more than 640 digits, as `packaging`
/// converted each under the limit of that moment; and for a distribution's
/// version only when the lock selects exactly one version of it. A refusal about one distribution comes
/// after the earlier ones were asked about. No calls means neither a lock
/// read nor an observation.
pub fn verify_uv<H: PythonInstallation>(
    bytes: &[u8],
    calls: &[&str],
    host: &mut H,
) -> Result<Vec<Finding>, UvFailure<H::Error>> {
    const IDENTITY: &str = "uv package identity";
    const VERSION: &str = "uv package version";
    if calls.is_empty() {
        return Ok(Vec::new());
    }
    let root = read_uv(bytes).map_err(UvFailure::Lock)?;
    let mut modules: Vec<String> = Vec::new();
    for call in calls {
        let module = call.split('.').next().unwrap_or(call);
        if !modules.iter().any(|known| known == module) {
            modules.push(module.to_owned());
        }
    }
    let providers = host.providers(&modules).map_err(UvFailure::Host)?;
    let mut findings = Vec::new();
    let mut needed = BTreeSet::from(["yamaa".to_owned()]);
    for module in &modules {
        match providers.get(module).filter(|names| !names.is_empty()) {
            Some(names) => {
                for name in names {
                    needed.insert(canonical_name(name).ok_or(UvFailure::Distribution)?);
                }
            }
            None => {
                if !host.standard_library(module).map_err(UvFailure::Host)? {
                    findings.push(Finding {
                        package: module.clone(),
                        reason: Reason::DistributionNotIdentified,
                        expected: Vec::new(),
                        actual: None,
                    });
                }
            }
        }
    }
    let mut records: BTreeMap<String, Vec<&toml::Table>> = BTreeMap::new();
    for record in root
        .get("package")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
    {
        let record = record.as_table().ok_or(UvFailure::Lock(IDENTITY))?;
        let name = record
            .get("name")
            .and_then(toml::Value::as_str)
            .and_then(canonical_name)
            .ok_or(UvFailure::Lock(IDENTITY))?;
        if needed.contains(&name) {
            records.entry(name).or_default().push(record);
        }
    }
    let mut environment = None;
    for name in needed {
        // Versions that denote the same version count once, as the first
        // record spells it.
        let mut expected: Vec<version::Version> = Vec::new();
        for record in records.get(&name).into_iter().flatten() {
            if !selected(record, &mut environment, host)? {
                continue;
            }
            let text = record
                .get("version")
                .and_then(toml::Value::as_str)
                .ok_or(UvFailure::Lock(VERSION))?;
            let locked = read_version(text, host)?.map_err(|refusal| match refusal {
                version::Refusal::Digits { digits, limit } => UvFailure::Digits {
                    origin: VERSION,
                    digits,
                    limit,
                },
                version::Refusal::Invalid | version::Refusal::Unread => UvFailure::Lock(VERSION),
            })?;
            if !expected.contains(&locked) {
                expected.push(locked);
            }
        }
        expected.sort();
        let choices = expected
            .iter()
            .map(|locked| print_version(locked, host))
            .collect::<Result<Vec<_>, _>>()?;
        if expected.len() != 1 {
            findings.push(Finding {
                package: name,
                reason: if expected.is_empty() {
                    Reason::VersionNotLocked
                } else {
                    Reason::AmbiguousLockVersion
                },
                expected: choices,
                actual: None,
            });
            continue;
        }
        let (reason, actual) = match host.version(&name).map_err(UvFailure::Host)? {
            Installed::Missing => (Reason::PackageNotInstalled, None),
            Installed::Unreadable => (Reason::InvalidInstalledVersion, None),
            // A version that is no version is a finding, but one with a
            // number too long to convert refuses, as it did in `packaging`.
            Installed::Version(text) => match read_version(&text, host)? {
                Err(version::Refusal::Invalid | version::Refusal::Unread) => {
                    (Reason::InvalidInstalledVersion, Some(text))
                }
                Err(version::Refusal::Digits { digits, limit }) => {
                    return Err(UvFailure::Digits {
                        origin: "installed version",
                        digits,
                        limit,
                    })
                }
                Ok(installed) if installed != expected[0] => (Reason::VersionMismatch, Some(text)),
                Ok(_) => continue,
            },
        };
        findings.push(Finding {
            package: name,
            reason,
            expected: choices,
            actual,
        });
    }
    Ok(findings)
}

//! The host-internal seam (#5080): what the Python and R bindings and the
//! command line's binary share with the facade beyond its frozen surface.
//! The 1.0 stability contract does not cover it (`rust/interface/README.md`):
//! any release may change it.

use std::ffi::OsString;
use std::num::NonZeroUsize;

use crate::diagnostic::context_value_to_core;
use crate::host::functions::HostPayload;
use crate::scalar::ScalarRef;
use crate::text::Action;
use crate::{
    ContextValue, Failure, HostLanguage, OdmOptions, Partitions, Run, Summary, TableError,
};

mod locks;
pub mod worker;

pub use locks::{
    decode_renv_lock, verify_uv_lock, InstalledDistributions, InstalledVersion, RenvLock,
};

/// What `run` observed, as JSON, missing when the run never began; with
/// `measured`, beside the measurements its operation took, which a run that
/// never began still has.
pub fn observations(run: &Run, measured: bool) -> Option<String> {
    match measured {
        true => Some(run.build.measured_observations()),
        false => run.build.observations(),
    }
}

/// Why `language`'s host values cannot hold `value` exactly, or none when
/// they can, so a value is refused rather than changed (FUNC-9). R
/// holds an int as a double, exact only up to 2^53 in magnitude, and an R
/// string holds no NUL and at most 2^31 - 1 bytes; Python holds every
/// value.
pub fn unheld(language: HostLanguage, value: ScalarRef<'_>) -> Option<String> {
    match (language, value) {
        (HostLanguage::R, ScalarRef::Int(value)) if value.unsigned_abs() > 1 << 53 => Some(
            format!("integer {value} is beyond 2^53 and cannot be held exactly by an R double"),
        ),
        (HostLanguage::R, ScalarRef::Str(text)) if text.contains('\0') => {
            Some("text containing NUL cannot be held by an R character vector".into())
        }
        (HostLanguage::R, ScalarRef::Str(text)) if i32::try_from(text.len()).is_err() => {
            Some("text longer than 2^31 - 1 bytes cannot be held by an R string".into())
        }
        _ => None,
    }
}

/// The partitions with the threads a host's `threads` argument gives
/// (#4193): a positive whole number, which saturates at the most this
/// platform counts, or a missing value, which keeps the default. `None` for
/// any other value, which the host refuses as an argument it cannot take.
pub fn threads(
    language: HostLanguage,
    partitions: Partitions,
    threads: &ContextValue,
) -> Option<Partitions> {
    if matches!(threads, ContextValue::Null) {
        return Some(partitions);
    }
    let count = match whole(language, threads)? {
        Whole::Count(count) => usize::try_from(count).unwrap_or(usize::MAX),
        Whole::Beyond => usize::MAX,
        Whole::Negative => return None,
    };
    NonZeroUsize::new(count).map(|count| partitions.with_threads(count))
}

/// The ODM options a host's limit arguments give, admitted before `source`
/// is read. Validation follows the reader's order: bytes, members, then
/// depth.
pub fn odm_options(
    language: HostLanguage,
    source: &str,
    max_archive_members: ContextValue,
    max_expanded_bytes: ContextValue,
    max_xml_depth: ContextValue,
) -> Result<OdmOptions, Failure> {
    use yamaa_core::odm_items::Options;
    let admit = |name: &str, minimum: u64, maximum: u64, value: ContextValue| {
        let number = match whole(language, &value) {
            Some(Whole::Count(number)) => Some(number),
            _ => None,
        };
        if let Some(number) = number.filter(|number| (minimum..=maximum).contains(number)) {
            return Ok(number);
        }
        let shown = context_value_to_core(&integral(language, value));
        let issue = yamaa_core::diagnostic::invalid_odm_limit(name, minimum, shown);
        Err(Failure::from_issues(Action::Read(source), &[issue]))
    };
    let largest = usize::MAX as u64;
    let bytes = admit(
        "max_expanded_bytes",
        Options::MIN_EXPANDED_BYTES,
        u64::MAX,
        max_expanded_bytes,
    )?;
    let members = admit(
        "max_archive_members",
        Options::MIN_ARCHIVE_MEMBERS,
        largest,
        max_archive_members,
    )?;
    let depth = admit(
        "max_xml_depth",
        Options::MIN_XML_DEPTH as u64,
        largest,
        max_xml_depth,
    )?;
    Ok(OdmOptions::new()
        .with_max_expanded_bytes(bytes)
        .with_max_archive_members(members as usize)
        .with_max_xml_depth(depth as usize))
}

pub fn input_failure(error: TableError, specification: &str, alias: &str) -> Failure {
    error.at_input(specification, alias)
}

/// What an exported stream keeps until its foreign consumer releases its
/// reader, told when a pull ends the stream.
#[cfg(feature = "arrow")]
pub trait StreamLifetime: Send + 'static {
    /// The pull that ended the stream, by its end or by its error, has
    /// released the run's state; it is told once, on the pulling thread,
    /// before the pull returns.
    fn ended(&mut self);
}

#[cfg(feature = "arrow")]
pub fn stream_with_lifetime(
    batches: crate::Batches,
    lifetime: impl StreamLifetime,
) -> crate::FFI_ArrowArrayStream {
    batches.into_stream_with_lifetime(lifetime)
}

pub fn failure_cause(failure: &Failure) -> Option<&HostPayload> {
    failure.cause.as_ref()
}

pub fn spec_summary(path: &str) -> Summary {
    Summary::lazy("spec", path)
}

pub fn project_summary(path: &str) -> Summary {
    Summary::lazy("project", path)
}

/// Whether `arguments` name a command with cancellation checkpoints, whose
/// token the client polls.
pub fn cooperative(arguments: &[OsString]) -> bool {
    crate::cli::cooperative(arguments)
}

/// The largest magnitude up to which every whole number is a double: a
/// double beyond it may already have been rounded.
const EXACT_DOUBLE: f64 = 9_007_199_254_740_992.0;

enum Whole {
    Count(u64),
    Beyond,
    Negative,
}

/// `value` as a whole number: an integer, of any width, or, from R alone,
/// a double that holds one exactly. `None` for any other value.
fn whole(language: HostLanguage, value: &ContextValue) -> Option<Whole> {
    match value {
        ContextValue::Int(value) => {
            Some(u64::try_from(*value).map_or(Whole::Negative, Whole::Count))
        }
        // An integer beyond 64 bits, as Python gives it.
        ContextValue::Wide(text) => {
            let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
            match text.strip_prefix('-') {
                Some(rest) if digits(rest) => Some(Whole::Negative),
                None if digits(text) => {
                    Some(text.parse::<u64>().map_or(Whole::Beyond, Whole::Count))
                }
                _ => None,
            }
        }
        ContextValue::Float(value)
            if language == HostLanguage::R
                && value.is_finite()
                && value.fract() == 0.0
                && value.abs() <= EXACT_DOUBLE =>
        {
            Some(match *value < 0.0 {
                true => Whole::Negative,
                false => Whole::Count(*value as u64),
            })
        }
        _ => None,
    }
}

/// `value` as a diagnostic shows it: R's exact whole double, R's spelling
/// of a whole number, has the spelling of the integer Python gives; a
/// Python `float` keeps its own.
fn integral(language: HostLanguage, value: ContextValue) -> ContextValue {
    match value {
        ContextValue::Float(number)
            if language == HostLanguage::R
                && number.is_finite()
                && number.fract() == 0.0
                && number.abs() <= EXACT_DOUBLE =>
        {
            ContextValue::Int(number as i64)
        }
        value => value,
    }
}

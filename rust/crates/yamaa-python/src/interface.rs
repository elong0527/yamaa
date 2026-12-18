//! The interface handshake of the Python binding, the gate that every native
//! function passes, and the census of the binding's live handles
//! (`rust/interface/README.md`, "Version and feature handshake").
//!
//! Until a negotiation is accepted, every other module function refuses with
//! a `StateError`; a result handle only comes from such a function, so its
//! methods need no gate of their own.
use pyo3::{
    prelude::*,
    types::{PyBool, PyDict, PyInt, PyList, PyString, PyTuple},
};
use yamaa_boundary::{Census, EngineFacts, Gate, Outcome, Value, DEPTH};

static GATE: Gate = Gate::new();

pub(crate) static CENSUS: Census = Census::new();

/// Refuse a native call until the interface handshake succeeds, with the
/// binding's ordinary boundary refusal, as a busy handle is refused.
pub(crate) fn gate() -> PyResult<()> {
    GATE.pass()
        .map_err(|closed| Python::attach(|py| crate::errors::message(py, true, closed.to_string())))
}

#[pyfunction]
pub fn _interface_handshake<'py>(
    py: Python<'py>,
    request: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    // The engine information names no host version, which nothing here reads.
    let info = yamaa::info(yamaa::Host::Python, None);
    let engine = EngineFacts::new(&info.features, yamaa::VERSION, &info.language_versions);
    let record = PyDict::new(py);
    match GATE.negotiate(&value(request, 0), &engine) {
        Outcome::Accepted(accepted) => {
            record.set_item("accepted", true)?;
            record.set_item("version", accepted.version)?;
            record.set_item("enabled", accepted.enabled)?;
            record.set_item("supported", accepted.supported)?;
            record.set_item("core_version", accepted.core_version)?;
            record.set_item("language_versions", accepted.language_versions)?;
        }
        Outcome::Refused(refusal) => {
            record.set_item("accepted", false)?;
            record.set_item("requested_version", refusal.requested_version)?;
            record.set_item("supported_version", refusal.supported_version)?;
            record.set_item("reason", refusal.reason.as_str())?;
            record.set_item("missing_features", refusal.missing_features)?;
        }
    }
    Ok(record)
}

/// The live native handles by kind, in the census's order: the private
/// accessor of the handle lifetime suites.
#[pyfunction]
pub fn _live_handles(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    gate()?;
    let counts = PyDict::new(py);
    for (kind, count) in CENSUS.counts() {
        counts.set_item(kind.as_str(), count)?;
    }
    Ok(counts)
}

fn value(object: &Bound<'_, PyAny>, depth: usize) -> Value {
    if object.is_instance_of::<PyBool>() {
        Value::Other
    } else if let Ok(integer) = object.cast::<PyInt>() {
        integer
            .extract::<i64>()
            .map_or(Value::Other, Value::Integer)
    } else if let Ok(text) = object.cast::<PyString>() {
        text.to_str()
            .map_or(Value::Other, |text| Value::Text(text.to_owned()))
    } else if depth >= DEPTH {
        Value::Other
    } else if let Ok(list) = object.cast::<PyList>() {
        Value::List(list.iter().map(|item| value(&item, depth + 1)).collect())
    } else if let Ok(tuple) = object.cast::<PyTuple>() {
        Value::List(tuple.iter().map(|item| value(&item, depth + 1)).collect())
    } else if let (0, Ok(mapping)) = (depth, object.cast::<PyDict>()) {
        Value::Map(
            mapping
                .iter()
                .map(|(key, item)| (key_text(&key), value(&item, depth + 1)))
                .collect(),
        )
    } else {
        Value::Other
    }
}

fn key_text(key: &Bound<'_, PyAny>) -> String {
    key.cast::<PyString>()
        .ok()
        .and_then(|key| key.to_str().ok())
        .map_or_else(String::new, str::to_owned)
}

//! The host-functions port (#2845 section 2, "Five ports"): the one way a
//! build reaches a host's project functions. Core calls out through it across
//! the dependency rule (#3030 section 2.10).
//!
//! Every method runs on the caller's thread. A host failure is the port's
//! own `Error`, which the engine retains unchanged; an interrupt the port
//! classifies ends activation at once, and the facade answers it with
//! `Error::Cancelled` (#3030 D46, #3260).
use crate::{
    function_invocation::{Argument, HostError},
    function_signature::{LogicalSignature, ProjectFunctionIdentity},
    project_environment::LockReference,
    project_function::Language,
    value::Value,
};

#[derive(Clone, Copy, Debug)]
pub struct Lock<'a> {
    pub reference: &'a LockReference,
    pub bytes: &'a [u8],
}

/// Lock verification covers yamaa and only the packages of the selected called
/// functions; each host identifies its standard-library exemptions without
/// importing code.
pub trait HostFunctions {
    type Handle;
    type Error;
    fn is_empty(&self) -> bool {
        false
    }
    fn verify_lock(
        &mut self,
        language: Language,
        lock: Lock<'_>,
        functions: &[ProjectFunctionIdentity],
    ) -> Result<(), Self::Error>;
    fn bind(
        &mut self,
        identity: &ProjectFunctionIdentity,
        signature: &LogicalSignature,
    ) -> Result<Self::Handle, Self::Error>;
    fn is_interrupt(&self, _error: &Self::Error) -> bool {
        false
    }
    fn invoke(
        &mut self,
        handle: &Self::Handle,
        arguments: &[Argument<'_>],
    ) -> Result<Value, HostError<Self::Error>>;
}

/// The host-functions port of an engine without project functions (#3030
/// D110, D123). Activation refuses the functions a build calls before binding
/// any, and the build reports that refusal before it reads any input, at the
/// first derivation that calls one (D221). Only [`HostFunctions::is_empty`] is
/// ever asked.
pub struct Empty<E>(std::marker::PhantomData<fn() -> E>);

impl<E> Empty<E> {
    pub const fn new() -> Self {
        Self(std::marker::PhantomData)
    }
}

impl<E> Default for Empty<E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E> HostFunctions for Empty<E> {
    type Handle = std::convert::Infallible;
    type Error = E;
    fn is_empty(&self) -> bool {
        true
    }
    fn verify_lock(
        &mut self,
        _: Language,
        _: Lock<'_>,
        _: &[ProjectFunctionIdentity],
    ) -> Result<(), E> {
        unreachable!("activation verifies no lock through the empty port")
    }
    fn bind(
        &mut self,
        _: &ProjectFunctionIdentity,
        _: &LogicalSignature,
    ) -> Result<Self::Handle, E> {
        unreachable!("activation binds nothing through the empty port")
    }
    fn invoke(&mut self, handle: &Self::Handle, _: &[Argument<'_>]) -> Result<Value, HostError<E>> {
        match *handle {}
    }
}

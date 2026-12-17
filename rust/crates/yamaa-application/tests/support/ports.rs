use std::{collections::BTreeMap, convert::Infallible, sync::Arc};
use yamaa_core::{
    function_invocation::{Argument, HostError},
    function_signature::{LogicalSignature, ProjectFunctionIdentity},
    host_functions::{HostFunctions, Lock},
    project_environment::LockKind,
    project_function::Language,
    resolver::{Captured, Failure, Located, Name, Resolver},
    value::Value,
};

pub const UV_LOCK: &str = "version = 1\npackage = []\n";
pub const RENV_LOCK: &str = r#"{"R":{"Version":"4.6.1"},"Packages":{}}"#;

pub fn lock(kind: LockKind) -> &'static str {
    match kind {
        LockKind::Uv => UV_LOCK,
        LockKind::Renv => RENV_LOCK,
    }
}

/// The host-functions port's empty double: a build that calls a project
/// function gets D110's refusal before anything enters the port, so its other
/// methods are never reached.
pub struct NoFunctions;

impl HostFunctions for NoFunctions {
    type Handle = ();
    type Error = Infallible;
    fn is_empty(&self) -> bool {
        true
    }
    fn verify_lock(
        &mut self,
        _: Language,
        _: Lock<'_>,
        _: &[ProjectFunctionIdentity],
    ) -> Result<(), Infallible> {
        panic!("a run without project functions verified a lock")
    }
    fn bind(
        &mut self,
        _: &ProjectFunctionIdentity,
        _: &LogicalSignature,
    ) -> Result<(), Infallible> {
        panic!("a run without project functions bound a function")
    }
    fn invoke(&mut self, _: &(), _: &[Argument<'_>]) -> Result<Value, HostError<Infallible>> {
        panic!("a run without project functions called a function")
    }
}

/// A capture of an input the double does not serve fails the test, so a source
/// a test did not script can never be read.
pub struct Sources {
    bytes: BTreeMap<String, Arc<[u8]>>,
    key: Key,
    captured: Vec<String>,
}

enum Key {
    Path,
    Any,
}

impl Sources {
    pub fn by_path<'a>(sources: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Self {
        Self::new(sources, Key::Path)
    }

    pub fn any(bytes: &[u8]) -> Self {
        Self::new([("", bytes)], Key::Any)
    }

    fn new<'a>(sources: impl IntoIterator<Item = (&'a str, &'a [u8])>, key: Key) -> Self {
        Self {
            bytes: sources
                .into_iter()
                .map(|(key, bytes)| (key.to_owned(), Arc::from(bytes)))
                .collect(),
            key,
            captured: Vec::new(),
        }
    }

    /// The names of the inputs captured, in order, one entry per capture.
    pub fn captured(&self) -> &[String] {
        &self.captured
    }

    pub fn reads(&self) -> usize {
        self.captured.len()
    }
}

impl Resolver for Sources {
    type Error = Infallible;
    fn inspect(&mut self, name: Name<'_>) -> Result<Located, Infallible> {
        let Name::Input(source) = name else {
            panic!("the test serves inputs only, not {name:?}")
        };
        Ok(Located {
            identity: source.path.clone(),
            display_path: source.path.clone(),
        })
    }
    fn capture(&mut self, name: Name<'_>) -> Result<Captured, Infallible> {
        let Name::Input(source) = name else {
            panic!("the test serves inputs only, not {name:?}")
        };
        self.captured.push(source.name.clone());
        let key = match self.key {
            Key::Path => source.path.as_str(),
            Key::Any => "",
        };
        let bytes = self.bytes.get(key).unwrap_or_else(|| {
            panic!(
                "the test serves no bytes for input {} at {}",
                source.name, source.path
            )
        });
        Ok(Captured::resource(Arc::clone(bytes), true))
    }
    fn failure(&self, _: Name<'_>, error: &Infallible) -> Option<Failure> {
        match *error {}
    }
    fn rebase(&mut self, _: &Located, _: &Located, _: &str) -> Result<String, Infallible> {
        panic!("the test serves no layers to rebase")
    }
}

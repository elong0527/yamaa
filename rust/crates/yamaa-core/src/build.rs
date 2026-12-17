pub struct Request<'a> {
    pub specification: &'a str,
    pub environment: Option<&'a str>,
}

pub fn without_environment(
    host: Option<crate::project_function::Language>,
) -> crate::project_environment::ExecutionEnvironment {
    crate::project_environment::ExecutionEnvironment::without_project(host)
}

fn capture_root<R: crate::resolver::Resolver>(
    resolver: &mut R,
    written: &str,
) -> Result<crate::project_preparation::Source, R::Error> {
    let entry = crate::resolver::Name::Entry {
        declaring: None,
        written,
    };
    let identity = resolver.inspect(entry)?.identity;
    let bytes = resolver.capture(entry)?.bytes.to_vec();
    Ok(crate::project_preparation::Source { identity, bytes })
}

#[derive(Debug, thiserror::Error)]
pub enum EnvironmentFailure<E, D, X, R> {
    #[error("build resource: {0:?}")]
    Resource(E),
    #[error("build preparation: {0:?}")]
    Preparation(crate::project_preparation::Failure<E, D, X, R>),
}

pub(crate) type EnvironmentPreparation<R, D> = Result<
    crate::project_preparation::PreparedEnvironment<
        <D as crate::decoder::Decoder>::Admitted,
        <D as crate::decoder::Decoder>::Raw,
    >,
    EnvironmentFailure<
        <R as crate::resolver::Resolver>::Error,
        <D as crate::decoder::Decoder>::Admitted,
        <D as crate::decoder::Decoder>::DocumentError,
        <D as crate::decoder::Decoder>::Raw,
    >,
>;

pub fn prepare_environment<R: crate::resolver::Resolver, D: crate::decoder::Decoder>(
    resolver: &mut R,
    decoder: &mut D,
    written: &str,
    host: Option<crate::project_function::Language>,
) -> EnvironmentPreparation<R, D> {
    let source = capture_root(resolver, written).map_err(EnvironmentFailure::Resource)?;
    crate::project_preparation::prepare(decoder, source, host, resolver)
        .map_err(EnvironmentFailure::Preparation)
}

/// The Preparation half of a build. Every build of a specification, alone or
/// as a member of a project run, prepares through this one phase.
pub fn compile<T, F>(
    scope: crate::application_observer::Scope<'_>,
    prepare: impl FnOnce() -> Result<T, F>,
) -> Result<T, F> {
    use crate::application_observer::{Outcome, Phase};
    scope.phase(Phase::Preparation);
    let prepared = prepare();
    scope.exit(Phase::Preparation, Outcome::from_result(&prepared));
    prepared
}

/// The Build and Finished half of a build: one run of a prepared member. One
/// preparation can serve many runs; each run's study state lives in that run alone.
pub fn run<T, F>(
    scope: crate::application_observer::Scope<'_>,
    build: impl FnOnce() -> Result<T, F>,
) -> Result<T, F> {
    use crate::application_observer::{Outcome, Phase};
    scope.phase(Phase::Build);
    let result = build();
    scope.exit(Phase::Build, Outcome::from_result(&result));
    finish(scope);
    result
}

pub fn domain<P, T, F>(
    scope: crate::application_observer::Scope<'_>,
    prepare: impl FnOnce() -> Result<P, F>,
    build: impl FnOnce(&P) -> Result<T, F>,
) -> Result<T, F> {
    match compile(scope, prepare) {
        Ok(prepared) => run(scope, || build(&prepared)),
        Err(error) => {
            finish(scope);
            Err(error)
        }
    }
}

pub fn finish(scope: crate::application_observer::Scope<'_>) {
    scope.phase(crate::application_observer::Phase::Finished);
}

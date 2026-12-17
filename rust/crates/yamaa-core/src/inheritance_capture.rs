use crate::project_preparation::Source;

#[derive(Debug)]
pub struct CapturedParent<R> {
    source: Source,
    raw: R,
}
impl<R> CapturedParent<R> {
    pub fn new(source: Source, raw: R) -> Self {
        Self { source, raw }
    }
    pub fn source(&self) -> &Source {
        &self.source
    }
    pub fn raw(&self) -> &R {
        &self.raw
    }
}
#[derive(Debug, PartialEq, thiserror::Error)]
pub enum SourceFailure<E, X> {
    #[error("inheritance capture host: {0:?}")]
    Host(E),
    #[error("inheritance capture admission: {0:?}")]
    Admission(X),
}

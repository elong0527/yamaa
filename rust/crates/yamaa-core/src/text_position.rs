//! The positional text operations (TEXT-13, TEXT-14, TEXT-16). A position
//! counts Unicode scalar values from 1, never bytes, so a text splits the same
//! way on every host.
use crate::json::Value as V;
use crate::portable_regex::is_space;
use crate::{
    diagnostic::{ConditionCode as C, Diagnostic},
    table::ValueRef,
    text_missing::{Error, MissingCountedText, Step},
    value::Value,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DeclarationError {
    #[error("text substring shape")]
    Shape,
    #[error("text substring start")]
    Start,
    #[error("text substring length")]
    Length,
    #[error("text substring piece")]
    Piece,
    #[error("text substring start beside piece")]
    StartBesidePiece,
    #[error("text substring without start or piece")]
    StartRequired,
    #[error("text substring piece without length")]
    LengthRequired,
}

/// A position beyond `usize` stays valid and is held as `None`: no text
/// reaches such a `start` or `piece`, and such a `length` takes the rest, as
/// an omitted one does.
#[derive(Clone, Debug, PartialEq)]
pub struct StringSubstr {
    source: String,
    path: String,
    begin: Begin,
    length: Option<usize>,
    missing: Option<Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Begin {
    Start(Option<usize>),
    Piece(Option<usize>),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Fields<'a> {
    pub start: Option<&'a str>,
    pub length: Option<&'a str>,
    pub piece: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StringLength {
    source: String,
    path: String,
    missing: Option<Value>,
}

impl StringSubstr {
    /// Which fields are declared is judged before their values, and a `start`
    /// or `piece` below one is refused before a `length` below one.
    pub fn new(
        source: String,
        path: String,
        fields: Fields<'_>,
        missing: Option<Value>,
    ) -> Result<Self, DeclarationError> {
        if source.is_empty() || path.is_empty() {
            return Err(DeclarationError::Shape);
        }
        let begin = match (fields.start, fields.piece, fields.length) {
            (Some(_), Some(_), _) => return Err(DeclarationError::StartBesidePiece),
            (None, None, _) => return Err(DeclarationError::StartRequired),
            (None, Some(_), None) => return Err(DeclarationError::LengthRequired),
            (Some(start), None, _) => Begin::Start(position(start, DeclarationError::Start)?),
            (None, Some(piece), Some(_)) => Begin::Piece(position(piece, DeclarationError::Piece)?),
        };
        let length = match fields.length {
            Some(length) => position(length, DeclarationError::Length)?,
            None => None,
        };
        Ok(Self {
            source,
            path,
            begin,
            length,
            missing,
        })
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub(crate) fn input_diagnostic(&self, actual: &'static str) -> Diagnostic {
        input_diagnostic(&self.source, &self.path, actual)
    }
    fn at_start(&self, text: &str, start: Option<usize>) -> Value {
        let Some(start) = start else {
            return Value::Missing;
        };
        let mut offsets = text
            .char_indices()
            .map(|(offset, _)| offset)
            .skip(start - 1);
        let Some(begin) = offsets.next() else {
            return Value::Missing;
        };
        let end = self
            .length
            .and_then(|length| offsets.nth(length - 1))
            .unwrap_or(text.len());
        Value::Str(text[begin..end].to_owned())
    }
    fn piece(&self, text: &str, piece: Option<usize>) -> Value {
        let Some(piece) = piece else {
            return Value::Missing;
        };
        let length = self.length.unwrap_or(usize::MAX);
        let mut rest = text;
        for _ in 1..piece {
            if rest.is_empty() {
                return Value::Missing;
            }
            rest = &rest[word_break(rest, length).1..];
        }
        if rest.is_empty() {
            return Value::Missing;
        }
        Value::Str(rest[..word_break(rest, length).0].to_owned())
    }
}

/// The byte offsets where the first piece of a nonempty `rest` ends and the
/// next begins: all of a text of at most `length` scalars; else after the
/// last word end among its first `length` scalars, with the whitespace after
/// it dropped; else after exactly `length` scalars (TEXT-16).
fn word_break(rest: &str, length: usize) -> (usize, usize) {
    let mut scalars = rest.char_indices().peekable();
    let mut word_end = None;
    let mut cut = rest.len();
    let mut taken = 0;
    while let Some((offset, scalar)) = scalars.next() {
        if taken == length {
            cut = offset;
            break;
        }
        taken += 1;
        let next = scalars
            .peek()
            .map(|&(next, scalar)| (next, is_space(scalar)));
        if let Some((next, true)) = next {
            if !is_space(scalar) {
                word_end = Some(next);
            }
        }
    }
    if cut == rest.len() {
        return (cut, cut);
    }
    match word_end {
        Some(end) => {
            let spaces = rest[end..]
                .char_indices()
                .find(|&(_, scalar)| !is_space(scalar))
                .map_or(rest.len(), |(offset, _)| end + offset);
            (end, spaces)
        }
        None => (cut, cut),
    }
}

impl MissingCountedText for StringSubstr {
    fn path(&self) -> &str {
        &self.path
    }
    fn missing(&self) -> Option<&Value> {
        self.missing.as_ref()
    }
    fn apply(&self, value: ValueRef<'_>) -> Result<Step, Error> {
        match value {
            ValueRef::Missing => Ok(Step::Recovered),
            ValueRef::Str(text) => Ok(Step::Value(match self.begin {
                Begin::Start(start) => self.at_start(text, start),
                Begin::Piece(piece) => self.piece(text, piece),
            })),
            other => Err(Error::Diagnostic(self.input_diagnostic(kind(other)))),
        }
    }
}

impl StringLength {
    pub fn new(source: String, path: String, missing: Option<Value>) -> Option<Self> {
        if source.is_empty() || path.is_empty() {
            return None;
        }
        Some(Self {
            source,
            path,
            missing,
        })
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub(crate) fn input_diagnostic(&self, actual: &'static str) -> Diagnostic {
        input_diagnostic(&self.source, &self.path, actual)
    }
}

impl MissingCountedText for StringLength {
    fn path(&self) -> &str {
        &self.path
    }
    fn missing(&self) -> Option<&Value> {
        self.missing.as_ref()
    }
    fn apply(&self, value: ValueRef<'_>) -> Result<Step, Error> {
        match value {
            ValueRef::Missing => Ok(Step::Recovered),
            ValueRef::Str(text) => Ok(Step::Value(Value::Int(length(text)))),
            other => Err(Error::Diagnostic(self.input_diagnostic(kind(other)))),
        }
    }
}

/// The count SUB-8's `length` bounds. A text holds fewer scalars than bytes,
/// so the count always fits.
fn length(text: &str) -> i64 {
    i64::try_from(text.chars().count()).unwrap_or(i64::MAX)
}

impl DeclarationError {
    pub fn diagnostic(self, path: &str) -> Option<Diagnostic> {
        let (code, field) = match self {
            Self::Start => (C::StrSubstrPosition, "start"),
            Self::Length => (C::StrSubstrPosition, "length"),
            Self::Piece => (C::StrSubstrPiece, "piece"),
            Self::StartBesidePiece => (C::StrSubstrStartBesidePiece, "start"),
            Self::StartRequired => (C::StrSubstrFieldRequired, "start"),
            Self::LengthRequired => (C::StrSubstrFieldRequired, "length"),
            Self::Shape => return None,
        };
        if path.is_empty() {
            return None;
        }
        let context: Vec<(&str, String)> = match self {
            Self::Start | Self::Length | Self::Piece => {
                vec![("expected", format!("a positive integer {field}"))]
            }
            Self::StartBesidePiece => vec![
                ("class", "str_substr".into()),
                ("field", field.into()),
                ("identifier", field.into()),
            ],
            _ => vec![("class", "str_substr".into()), ("field", field.into())],
        };
        Some(Diagnostic::new(
            code,
            vec![format!("{path}.{field}")],
            context
                .into_iter()
                .map(|(key, value)| (key.into(), V::String(value)))
                .collect(),
        ))
    }
}

fn position(text: &str, below: DeclarationError) -> Result<Option<usize>, DeclarationError> {
    let digits = |text: &str| {
        text.as_bytes()
            .first()
            .is_some_and(|first| matches!(first, b'1'..=b'9'))
            && text.bytes().all(|byte| byte.is_ascii_digit())
    };
    if text == "0" || text.strip_prefix('-').is_some_and(digits) {
        return Err(below);
    }
    if !digits(text) {
        return Err(DeclarationError::Shape);
    }
    Ok(text.parse().ok())
}

pub(crate) fn input_diagnostic(source: &str, path: &str, actual: &'static str) -> Diagnostic {
    text_input(source, format!("{path}.source"), actual)
}

/// Every text verb's refusal of a source that is not text (TEXT-1).
pub(crate) fn text_input(source: &str, spec_path: String, actual: &'static str) -> Diagnostic {
    needs_text(C::StrCaseInput, source, spec_path, actual)
}

/// The refusal of a source that must be text, a text verb's or a mapping's
/// (EXPR-11). A type that converts to `str` (VALUE-3) records it as
/// `convert_to`, the type to derive the source as before reading it.
pub(crate) fn needs_text(code: C, source: &str, spec_path: String, actual: &str) -> Diagnostic {
    let mut context: crate::diagnostic::Context =
        [("source", source), ("expected", "str"), ("actual", actual)]
            .into_iter()
            .map(|(name, value)| (name.into(), V::String(value.into())))
            .collect();
    if matches!(actual, "int" | "float" | "date" | "datetime" | "time") {
        context.insert("convert_to".into(), V::String("str".into()));
    }
    Diagnostic::new(code, vec![spec_path], context)
}

fn kind(value: ValueRef<'_>) -> &'static str {
    value
        .value_type()
        .filter(|&kind| kind != crate::value::ValueType::Str)
        .map(crate::value::ValueType::name)
        .expect("missing and text are answered")
}

use crate::json::Value as V;
use crate::{
    diagnostic::{ConditionCode as C, Diagnostic},
    table::ValueRef,
    text_missing::{Error, MissingCountedText, Step},
    value::Value,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Upper,
    Lower,
    Sentence,
    Title,
    /// SAS `PROPCASE` (TEXT-5).
    Proper(Delimiters),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Delimiters(u128);

impl Delimiters {
    pub const PROPCASE: Self =
        Self(bit(b' ') | bit(b'/') | bit(b'-') | bit(b'(') | bit(b'.') | bit(b'\t'));

    pub fn new(list: &str) -> Option<Self> {
        let mut set = 0;
        for scalar in list.chars() {
            let member = u8::try_from(scalar).ok().filter(u8::is_ascii).map(bit)?;
            if set & member != 0 {
                return None;
            }
            set |= member;
        }
        (set != 0).then_some(Self(set))
    }

    fn contains(self, scalar: char) -> bool {
        u8::try_from(scalar)
            .ok()
            .filter(u8::is_ascii)
            .is_some_and(|byte| self.0 & bit(byte) != 0)
    }
}

const fn bit(byte: u8) -> u128 {
    1 << byte
}

/// `delimiters` written beside `to`, a mode that takes no list (TEXT-5, TIME-1).
pub(crate) fn delimiters_not_taken(path: &str, to: &str) -> Diagnostic {
    diagnostic(
        C::StrCaseDelimitersNotTaken,
        &format!("{path}.delimiters"),
        &[
            ("field", Value::Str("delimiters".into())),
            ("to", Value::Str(to.into())),
            ("identifier", Value::Str("delimiters".into())),
        ],
    )
}

pub(crate) fn delimiters_invalid(path: &str) -> Diagnostic {
    diagnostic(
        C::StrCaseDelimiters,
        &format!("{path}.delimiters"),
        &[(
            "expected",
            Value::Str("a non-empty string of ASCII characters, each listed once".into()),
        )],
    )
}
#[derive(Clone, Debug, PartialEq)]
pub struct StringCase {
    source: String,
    path: String,
    mode: Case,
    missing: Option<Value>,
}
impl StringCase {
    pub fn new(source: String, path: String, mode: Case, missing: Option<Value>) -> Option<Self> {
        if source.is_empty() || path.is_empty() {
            return None;
        }
        Some(Self {
            source,
            path,
            mode,
            missing,
        })
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub(crate) fn input_diagnostic(&self, actual: &'static str) -> Diagnostic {
        crate::text_position::input_diagnostic(&self.source, &self.path, actual)
    }
}
impl MissingCountedText for StringCase {
    fn path(&self) -> &str {
        &self.path
    }
    fn missing(&self) -> Option<&Value> {
        self.missing.as_ref()
    }
    fn apply(&self, value: ValueRef<'_>) -> Result<Step, Error> {
        match value {
            ValueRef::Missing => Ok(Step::Recovered),
            ValueRef::Str(text) => Ok(Step::Value(Value::Str(transform(text, self.mode)))),
            other => Err(Error::Diagnostic(
                self.input_diagnostic(
                    other
                        .value_type()
                        .map(crate::value::ValueType::name)
                        .expect("a present value of another type"),
                ),
            )),
        }
    }
}
fn diagnostic(code: C, path: &str, fields: &[(&str, Value)]) -> Diagnostic {
    Diagnostic::new(
        code,
        vec![path.into()],
        fields
            .iter()
            .map(|(name, value)| ((*name).into(), V::from(value.clone())))
            .collect(),
    )
}

/// ASCII substitution preserves every other scalar and its UTF-8 byte width.
pub fn transform(input: &str, mode: Case) -> String {
    let mut output = String::with_capacity(input.len());
    let mut in_word = false;
    // `proper` identifies delimiter positions in the lowered text before
    // raising any scalar.
    let mut previous = None;
    for (index, character) in input.chars().enumerate() {
        let substituted = match mode {
            Case::Upper => character.to_ascii_uppercase(),
            Case::Lower => character.to_ascii_lowercase(),
            Case::Sentence if index == 0 => character.to_ascii_uppercase(),
            Case::Sentence => character.to_ascii_lowercase(),
            Case::Title if character.is_ascii_alphabetic() => {
                let result = if in_word {
                    character.to_ascii_lowercase()
                } else {
                    character.to_ascii_uppercase()
                };
                in_word = true;
                result
            }
            Case::Title => {
                in_word = false;
                character
            }
            Case::Proper(delimiters) => match previous {
                None => character.to_ascii_uppercase(),
                Some(before) if delimiters.contains(before) => character.to_ascii_uppercase(),
                Some(_) => character.to_ascii_lowercase(),
            },
        };
        previous = Some(character.to_ascii_lowercase());
        output.push(substituted);
    }
    output
}

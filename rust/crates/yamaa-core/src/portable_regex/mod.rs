//! The portable regular-expression subset, shared by schema constraints,
//! predicates, extraction, replacement and completed-string column checks.
//!
//! [`parser`] admits the subset and lowers it to `regex` crate syntax. The
//! crate matches in time linear in the subject, with leftmost-first semantics:
//! the earliest starting match wins, and from that start the first successful
//! path when alternatives are tried left to right and greedy (lazy) quantifiers
//! prefer more (fewer) iterations. A capture inside a repetition reports the
//! last iteration that entered it, and once the minimum count is met an
//! iteration that matches the empty string ends the repetition. Matching has no
//! step budget and cannot fail; only compilation refuses, for syntax nesting or
//! compiled size.

mod parser;
mod scan;

use crate::limits::Limits;

/// ECMA-262 WhiteSpace and LineTerminator, without U+0085 (TEXT-8), as
/// inclusive scalar ranges: the one declaration of `\s`, which lowering
/// spells as a class and `str_substr` breaks a text at (TEXT-16).
const SPACE: [(u32, u32); 11] = [
    (0x9, 0xD),
    (0x20, 0x20),
    (0xA0, 0xA0),
    (0x1680, 0x1680),
    (0x2000, 0x200A),
    (0x2028, 0x2028),
    (0x2029, 0x2029),
    (0x202F, 0x202F),
    (0x205F, 0x205F),
    (0x3000, 0x3000),
    (0xFEFF, 0xFEFF),
];

/// Whether `scalar` is whitespace, a member of `\s` (TEXT-8).
pub fn is_space(scalar: char) -> bool {
    let scalar = u32::from(scalar);
    SPACE
        .iter()
        .any(|&(low, high)| (low..=high).contains(&scalar))
}

/// The fixed boundary a compilation refusal names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    /// Syntax nesting beyond `Limits::SEMANTIC_DEPTH`.
    Depth,
    /// A compiled program larger than `Limits::REGEX_SIZE` bytes.
    Size,
}

/// Invalid syntax owns TEXT-6; a resource refusal never masquerades as it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CompileError {
    #[error("regex invalid: byte={byte:?}, reason={reason:?}")]
    Invalid { byte: usize, reason: &'static str },
    #[error("regex limit: resource={resource:?}, limit={limit:?}")]
    Limit { resource: Resource, limit: usize },
}

/// Group zero is the whole match; None is an unentered group, Some("") an empty capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match<'s> {
    pub groups: Vec<Option<&'s str>>,
}

/// A compiled pattern; two patterns are equal when their sources are.
#[derive(Clone, Debug)]
pub struct Pattern {
    source: String,
    groups: usize,
    search: regex::Regex,
    full: regex::Regex,
    scan: scan::Scanner,
}
impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
    }
}
impl Eq for Pattern {}

/// The parser admits at most the semantic depth of crate syntax nesting; the
/// full-match wrapper adds a concatenation and a group. The crate compiles
/// recursively, so this also bounds its stack use.
const NEST_LIMIT: u32 = Limits::SEMANTIC_DEPTH as u32 + 2;

impl Pattern {
    /// Validate the subset, then compile the search and full-match programs.
    pub fn compile(source: &str) -> Result<Self, CompileError> {
        let lowered = parser::lower(source)?;
        debug_assert!(lowered.nesting <= Limits::SEMANTIC_DEPTH);
        let search = build(&lowered.pattern)?;
        let full = build(&format!(r"\A(?:{})\z", lowered.pattern))?;
        // The crate numbers groups by opening parenthesis, as the parser does,
        // but drops a repetition of at most zero iterations, such as `(a){0}`,
        // with the groups inside it: it keeps the number of a dropped group
        // that a later group follows, as an empty slot, and counts no dropped
        // group after its last kept one. Either kind is never entered (#5123).
        debug_assert!(search.captures_len() <= lowered.groups + 1);
        Ok(Self {
            source: source.into(),
            groups: lowered.groups,
            search,
            full,
            scan: scan::Scanner::new(&lowered.pattern, NEST_LIMIT, Limits::REGEX_SIZE),
        })
    }
    /// Count numbered captures; the whole match is group zero in returned results.
    pub fn group_count(&self) -> usize {
        self.groups
    }
    /// Whether the pattern matches anywhere in the subject.
    pub fn is_match(&self, subject: &str) -> bool {
        self.search.is_match(subject)
    }
    /// Whether one match spans the whole subject, as the schema `pattern`
    /// keyword requires. Alternatives that stop early do not hide later ones.
    pub fn is_full_match(&self, subject: &str) -> bool {
        self.full.is_match(subject)
    }
    /// The leftmost-first match and all of its groups.
    pub fn search<'s>(&self, subject: &'s str) -> Option<Match<'s>> {
        let found = self.search.captures(subject)?;
        let mut groups: Vec<_> = found
            .iter()
            .map(|group| group.map(|group| group.as_str()))
            .collect();
        // The groups the crate does not count were never entered.
        groups.resize(self.groups + 1, None);
        Some(Match { groups })
    }
    /// Every match of a left-to-right scan that resumes where the previous
    /// match ended, or one scalar later after an empty match (ECMA-262 global
    /// replacement with the Unicode flag). An empty match where a nonempty one
    /// ended still counts. Assertions see the whole subject. Spans are subject
    /// byte offsets.
    ///
    /// Up to [`Self::restart_bytes`], the crate's search restarts after each
    /// match: each restart reads at most the subject, so the scan stays
    /// linear with that constant, and the crate's automata make it fast. A
    /// longer subject uses backward checkpoints and recomputes one segment at
    /// a time ([`scan`]). Each backward column is computed at most twice, with
    /// work bounded by the program and sublinear workspace in subject length.
    pub fn search_all(&self, subject: &str) -> Vec<(usize, usize)> {
        if subject.len() <= self.restart_bytes() {
            self.restarted(subject)
        } else {
            self.scanned(subject)
        }
    }
    /// The longest subject [`Self::search_all`] scans by restarting a search:
    /// `RESTART_BYTES` for a program of at most `RESTART_STATES` states, and
    /// fewer in proportion for a larger one. The `portable_regex` fuzz target
    /// repeats a subject past it.
    #[doc(hidden)]
    pub fn restart_bytes(&self) -> usize {
        // A program holds at least its match state.
        (RESTART_BYTES * RESTART_STATES / self.scan.states()).min(RESTART_BYTES)
    }
    /// [`Self::search_all`] by each of its two scans, whatever the subject's
    /// length: the restarted search, then the checkpointed backward scan.
    /// They make the same choice, so they must agree; the `portable_regex`
    /// fuzz target compares them on both sides of `RESTART_BYTES` (#5089).
    /// Every other caller takes [`Self::search_all`].
    #[doc(hidden)]
    pub fn search_all_by_each_scan(&self, subject: &str) -> [Vec<(usize, usize)>; 2] {
        [self.restarted(subject), self.scanned(subject)]
    }
    /// The checkpointed backward scan from the leftmost match.
    fn scanned(&self, subject: &str) -> Vec<(usize, usize)> {
        match self.search.find(subject) {
            Some(first) => self.scan.search_all(subject, first.start()),
            None => Vec::new(),
        }
    }
    /// The scan by a search restarted after each match.
    fn restarted(&self, subject: &str) -> Vec<(usize, usize)> {
        let mut spans = Vec::new();
        let mut next = 0;
        while let Some(found) = self.search.find_at(subject, next) {
            spans.push((found.start(), found.end()));
            next = if found.is_empty() {
                match subject[found.end()..].chars().next() {
                    Some(scalar) => found.end() + scalar.len_utf8(),
                    None => break,
                }
            } else {
                found.end()
            };
        }
        spans
    }
}

/// The longest subject `search_all` scans by restarting a search, for a
/// program of at most `RESTART_STATES` states: its restarts read at most this
/// many bytes each, a quadratic cost bounded by a constant. That constant is
/// the worst case: a subject just under the limit with a pattern such as
/// `a+z|a` can cost about 4,096 times its length. Longer subjects use the
/// checkpointed backward scan instead of repeated searches.
const RESTART_BYTES: usize = 4096;

/// The largest program that restarts subjects of up to `RESTART_BYTES`. A
/// restart can cost the program's states for each byte it reads: the crate's
/// lazy DFA cannot cache the states of a large program over a varied subject,
/// and simulates the program instead. A larger program therefore restarts only
/// a subject whose bytes times states are at most `RESTART_BYTES` times
/// `RESTART_STATES`, so the restarted scan's worst case, the subject's bytes
/// squared times the states, stays within that of this program at
/// `RESTART_BYTES` (#5192).
const RESTART_STATES: usize = 64;

fn build(pattern: &str) -> Result<regex::Regex, CompileError> {
    regex::RegexBuilder::new(pattern)
        .size_limit(Limits::REGEX_SIZE)
        .nest_limit(NEST_LIMIT)
        .build()
        .map_err(|error| match error {
            regex::Error::CompiledTooBig(limit) => CompileError::Limit {
                resource: Resource::Size,
                limit,
            },
            // The lowering writes only escaped crate syntax within the nest limit.
            error => unreachable!("lowered pattern {pattern:?} was rejected: {error}"),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowering_spells_every_shorthand_and_escapes_every_literal() {
        for (source, lowered) in [
            (r"\d\D", "[0-9][^0-9]"),
            (r"\w\W", "[0-9A-Za-z_][^0-9A-Za-z_]"),
            (
                r"[\s]",
                r"[\x{9}-\x{D}\x{20}\x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}]",
            ),
            (".", r"[^\x{A}\x{D}\x{2028}\x{2029}]"),
            (r"\b\B", r"(?-u:\b)(?-u:\B)"),
            (r"[^a\D]", r"[^\x{61}[^0-9]]"),
            ("[]", r"[^\x{0}-\x{10FFFF}]"),
            ("[^]", r"[\x{0}-\x{10FFFF}]"),
            (r"\uD800", r"[^\x{0}-\x{10FFFF}]"),
            (r"[\uD800-\uE001]", r"[\x{E000}-\x{E001}]"),
            ("a.b#c d", r"a[^\x{A}\x{D}\x{2028}\x{2029}]b\x{23}c\x{20}d"),
            ("(?<x>a)(?:b)*?c{2,}d{3}", "(a)(?:b){0,}?c{2,}d{3}"),
            ("^a|b$", "^a|b$"),
        ] {
            assert_eq!(parser::lower(source).unwrap().pattern, lowered, "{source}");
        }
    }

    /// The measured nesting never undercounts the crate's own: each lowered
    /// pattern compiles with exactly that nest limit.
    #[test]
    fn measured_nesting_bounds_the_crate_count() {
        let mut sources = vec![
            "a".to_owned(),
            "ab".into(),
            "a|b".into(),
            "(a)*".into(),
            r"[^a\D]+".into(),
            r"[\w\s-]{2,3}?".into(),
            r"\bx\B|.$".into(),
            r"\uD800[\uD800-\uDFFF]".into(),
            "(?:(?:a|b)*c|d)+".into(),
        ];
        let mut nested = "a".to_owned();
        for _ in 0..32 {
            nested = format!("(?:a|b{nested}*c)");
        }
        sources.push(nested);
        sources.push("(".repeat(128) + "a" + &")".repeat(128));
        for source in sources {
            let lowered = parser::lower(&source).unwrap();
            assert!(
                regex::RegexBuilder::new(&lowered.pattern)
                    .nest_limit(lowered.nesting as u32)
                    .build()
                    .is_ok(),
                "{source}: {}",
                lowered.nesting
            );
        }
    }

    #[test]
    fn one_pass_scan_keeps_the_spans_of_a_restarted_search() {
        // Seam: the two paths of `search_all`, the backward pass of `scan`
        // and the crate's restarted leftmost-first search, which must agree
        // over overlapping alternatives, empty matches, assertions and the
        // epsilon cycles that repetitions of empty-matching patterns compile
        // to. Longer subjects also cross or skip checkpointed segments,
        // including boundaries inside a UTF-8 scalar. Fixtures reach only
        // the restarted path of short subjects.
        let atoms = [
            "a",
            "b",
            "\\u{E9}",
            ".",
            "",
            "^",
            "$",
            "\\b",
            "\\B",
            "[ab]",
            "a*",
            "a+?",
            "(?:a|)",
            "(?:a|b|)*",
            "(?:a*)*",
            "(?:a?b?)+",
            "(?:|a)*?",
            "(?:\\b|a)*",
        ];
        let mut subjects: Vec<String> = [
            "",
            "a",
            "b",
            "aa",
            "ab",
            "ba",
            "aab",
            "aaza",
            "abab",
            "aaaa",
            "baab",
            "a\u{E9}a",
            "\u{E9}\u{E9}b",
            "abba\u{1D400}ab",
            "bbaabbaaab",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        subjects.extend([
            "a".repeat(513),
            "a".repeat(257) + "z" + &"a".repeat(33),
            "#".repeat(37) + &"\u{E9}".repeat(257) + "a",
            "ab\u{1D400}".repeat(83),
        ]);
        let mut sources = vec![
            "a+z|a".to_owned(),
            "aa|a".into(),
            "a|".into(),
            "(?:a*)*b|a".into(),
            "(?:a|)+z|a".into(),
            "a*?".into(),
            "(?:a|ab)(?:c|bcd)?".into(),
            "((?:a|)*)*(?:b|)".into(),
        ];
        for first in atoms {
            for second in atoms {
                sources.push(format!("{first}{second}"));
                sources.push(format!("{first}|{second}"));
                sources.push(format!("(?:{first}{second})+|a"));
                sources.push(format!("(?:{first}|{second})*?b|{second}"));
            }
        }
        for source in &sources {
            let Ok(pattern) = Pattern::compile(source) else {
                continue;
            };
            for subject in &subjects {
                // A prefix the pattern may not match starts the pass after
                // byte zero, as a long subject's leftmost match does.
                for subject in [subject.to_owned(), format!("#{subject}")] {
                    assert_eq!(
                        pattern.scanned(&subject),
                        pattern.restarted(&subject),
                        "{source:?} over {subject:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_run_of_short_matches_scans_in_one_pass() {
        // Seam: the work of `search_all` over a long subject, which no
        // fixture observes. A restarted search reads to the end of the run
        // for each of the 2^20 matches, about 2^39 steps; one pass reads
        // each byte at most twice.
        let pattern = Pattern::compile("a+z|a").unwrap();
        let subject = "a".repeat(1 << 20);
        let spans = pattern.search_all(&subject);
        assert_eq!(spans.len(), 1 << 20, "one match per a");
        assert!(
            spans
                .iter()
                .enumerate()
                .all(|(at, &span)| span == (at, at + 1)),
            "each a alone"
        );
    }

    /// Twenty-four alternatives `.*a.{i}z`, then `a`: a program of thousands
    /// of states. No subject without `z` matches an alternative, but a
    /// search tries each to the end of a subject without line terminators.
    fn large_program() -> Pattern {
        let alternatives: Vec<_> = (1..=24).map(|i| format!(".*a.{{{i}}}z")).collect();
        Pattern::compile(&format!("(?:{})|a", alternatives.join("|"))).unwrap()
    }

    #[test]
    fn subjects_either_side_of_the_restart_limit_keep_every_match() {
        // Seam: the dispatch of `search_all` at `restart_bytes`, which no
        // fixture reaches: the last restarted length and the first scanned
        // one, each with a prefix the pattern does not match. A small
        // program switches at `RESTART_BYTES`, a large one sooner.
        for (label, pattern, prefix) in [
            ("a+z|a", Pattern::compile("a+z|a").unwrap(), 96),
            ("the large program", large_program(), 8),
        ] {
            let limit = pattern.restart_bytes();
            for length in [limit, limit + 1] {
                let subject = "#".repeat(prefix) + &"a".repeat(length - prefix);
                let expected: Vec<_> = (prefix..length).map(|at| (at, at + 1)).collect();
                assert_eq!(
                    pattern.search_all(&subject),
                    expected,
                    "{label}, {length} bytes"
                );
            }
        }
    }

    #[test]
    fn a_large_program_scans_a_subject_of_the_restart_limit_in_one_pass() {
        // Seam: the work of `search_all` when the crate's lazy DFA cannot
        // cache the program, which no fixture observes. A restarted search
        // reads to the end of the subject for each of its `a`s, simulating
        // thousands of states per byte: seconds in a release build, over a
        // minute in a debug one (#5192). One pass reads each byte at most
        // twice.
        // The subject is the binary numerals from one, `a` for a one and `b`
        // for a zero, varied enough that the DFA gives up.
        let subject: String = (1u32..)
            .flat_map(|number| format!("{number:b}").into_bytes())
            .map(|digit| if digit == b'1' { 'a' } else { 'b' })
            .take(RESTART_BYTES)
            .collect();
        let expected: Vec<_> = subject
            .match_indices('a')
            .map(|(at, _)| (at, at + 1))
            .collect();
        assert_eq!(
            large_program().search_all(&subject),
            expected,
            "each a alone"
        );
    }
}

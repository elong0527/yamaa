//! Text order deciding between collected date texts (CHECK-27).
//!
//! Text order puts a proper prefix first (VALUE-20), so collected date text
//! (TIME-7) recorded to two precisions, such as `2025-03-11` and
//! `2025-03-11T07:30`, orders by its length rather than by the time it
//! names.
//!
//! A run keeps, for each site where text order decided such a pair, the
//! least pair it decided. The least pair is the same whatever order the run
//! compares in and however often it compares one pair, so a run divided into
//! partitions reports what the whole run would.

use std::collections::BTreeMap;

pub fn decided<'t>(left: &'t str, right: &'t str) -> Option<(&'t str, &'t str)> {
    let (shorter, longer) = by_length(left, right)?;
    judged(shorter.as_bytes(), longer.as_bytes()).then_some((shorter, longer))
}

fn by_length<'t, T: AsRef<[u8]> + ?Sized>(left: &'t T, right: &'t T) -> Option<(&'t T, &'t T)> {
    match left.as_ref().len().cmp(&right.as_ref().len()) {
        std::cmp::Ordering::Less => Some((left, right)),
        std::cmp::Ordering::Greater => Some((right, left)),
        std::cmp::Ordering::Equal => None,
    }
}

/// Fields that begin with or follow an unknown one add no precision TIME-7
/// reads, so text order chose no precision there.
fn judged(shorter: &[u8], longer: &[u8]) -> bool {
    use crate::iso8601::{collected_bytes, known_prefix};
    if !longer.starts_with(shorter) {
        return false;
    }
    let (Some(shorter), Some(longer)) = (collected_bytes(shorter), collected_bytes(longer)) else {
        return false;
    };
    known_prefix(&longer).len() > known_prefix(&shorter).len()
}

/// Collected date text is ASCII, so each of its bytes is one character.
fn ascii(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Least(Option<(String, String)>);

impl Least {
    pub fn offer(&mut self, shorter: &str, longer: &str) {
        let less = self
            .0
            .as_ref()
            .is_none_or(|(least, most)| (shorter, longer) < (least.as_str(), most.as_str()));
        if less {
            self.0 = Some((shorter.to_owned(), longer.to_owned()));
        }
    }

    pub fn offer_bytes(&mut self, left: &[u8], right: &[u8]) {
        if let Some((shorter, longer)) = by_length(left, right) {
            if judged(shorter, longer) {
                self.offer(&ascii(shorter), &ascii(longer));
            }
        }
    }

    pub fn pair(&self) -> Option<(&str, &str)> {
        self.0
            .as_ref()
            .map(|(shorter, longer)| (shorter.as_str(), longer.as_str()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextDateOrder {
    pub path: String,
    pub shorter: String,
    pub longer: String,
}

impl TextDateOrder {
    /// A run raises it as no issue (CHECK-27).
    pub fn diagnostic(&self) -> crate::diagnostic::Diagnostic {
        use crate::json::Value as Json;
        crate::diagnostic::Diagnostic::new(
            crate::diagnostic::ConditionCode::TextDateOrder,
            vec![self.path.clone()],
            [
                ("longer".into(), Json::String(self.longer.clone())),
                ("shorter".into(), Json::String(self.shorter.clone())),
            ]
            .into(),
        )
    }

    pub fn check(&self) -> crate::run_report::Check {
        crate::run_report::Check::warning(self.path.clone(), self.diagnostic())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextDateOrders(BTreeMap<String, Least>);

impl TextDateOrders {
    pub fn record(&mut self, path: &str, shorter: &str, longer: &str) {
        match self.0.get_mut(path) {
            Some(least) => least.offer(shorter, longer),
            None => {
                let mut least = Least::default();
                least.offer(shorter, longer);
                self.0.insert(path.to_owned(), least);
            }
        }
    }

    pub fn merge(&mut self, other: Self) {
        for (path, least) in other.0 {
            if let Some((shorter, longer)) = least.pair() {
                self.record(&path, shorter, longer);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn met(&self, path: &str) -> bool {
        self.0.contains_key(path)
    }

    pub fn into_orders(self) -> Vec<TextDateOrder> {
        self.0
            .into_iter()
            .filter_map(|(path, least)| {
                let (shorter, longer) = least.0?;
                Some(TextDateOrder {
                    path,
                    shorter,
                    longer,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    // The judgement of a pair, and the least pair a site keeps, apart from
    // any run: the benchmark meets only the pairs its data holds.
    use super::*;

    type Case = (
        &'static str,
        &'static str,
        Option<(&'static str, &'static str)>,
    );

    #[test]
    fn text_order_decides_only_a_proper_prefix_between_collected_date_texts() {
        let cases: [Case; 17] = [
            (
                "2025-03-11",
                "2025-03-11T07:30",
                Some(("2025-03-11", "2025-03-11T07:30")),
            ),
            (
                "2025-03-11T08:00:00",
                "2025-03-11T08:00",
                Some(("2025-03-11T08:00", "2025-03-11T08:00:00")),
            ),
            ("2025", "2025-03", Some(("2025", "2025-03"))),
            ("2025-03-10", "2025-03-11T08:00", None),
            ("2025-03-11T08:00", "2025-03-11T08:00", None),
            ("2025-03-1", "2025-03-11", None),
            ("2025-03-11", "2025-03-11 08:00", None),
            ("Week 1", "Week 10", None),
            ("", "2025", None),
            // An unknown field ends the precision TIME-7 reads, so what
            // begins with it or follows it chooses no precision.
            ("2025", "2025---15", None),
            ("2025-03", "2025-03--T07", None),
            ("2025-03-11", "2025-03-11T-:30", None),
            ("2025---15", "2025---15T07:30", None),
            ("--03-11", "--03-11T07:30", None),
            ("2025-03-11T-", "2025-03-11T-:30", None),
            (
                "2025-03-11",
                "2025-03-11T07:-",
                Some(("2025-03-11", "2025-03-11T07:-")),
            ),
            ("2025", "2025-03--T07", Some(("2025", "2025-03--T07"))),
        ];
        for (left, right, expected) in cases {
            assert_eq!(decided(left, right), expected, "{left} against {right}");
        }
    }

    #[test]
    fn a_site_keeps_its_least_pair_whatever_order_it_meets_them() {
        let pairs = [
            ("2025-03-12", "2025-03-12T10:00"),
            ("2025-03-11T08:00", "2025-03-11T08:00:00"),
            ("2025-03-11", "2025-03-11T07:30"),
        ];
        let least = TextDateOrder {
            path: "intermediates.LAST_DOSE.filter".into(),
            shorter: "2025-03-11".into(),
            longer: "2025-03-11T07:30".into(),
        };
        let mut forward = TextDateOrders::default();
        let mut backward = TextDateOrders::default();
        for (shorter, longer) in pairs {
            forward.record(&least.path, shorter, longer);
        }
        for (shorter, longer) in pairs.iter().rev() {
            backward.record(&least.path, shorter, longer);
        }
        let mut merged = TextDateOrders::default();
        merged.record(&least.path, pairs[0].0, pairs[0].1);
        merged.merge(backward.clone());
        for (label, orders) in [
            ("forward", forward),
            ("backward", backward),
            ("merged", merged),
        ] {
            assert_eq!(orders.into_orders(), vec![least.clone()], "{label}");
        }
    }
}

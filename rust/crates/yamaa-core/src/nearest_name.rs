//! The known name a misspelled one most likely stands for, which an
//! `unknown_field` or `unknown_operation` finding gives as its `suggestion`.

/// The one variable or dataset nearest `name`, as [`nearest`] finds it, unless
/// one name continues the other at its start or end. CDISC names related
/// variables that way, as `AVAL` and `AVALC`, `TRTSDT` and `TRTSDTM`, or
/// `SUBJID` and `USUBJID`, so the two are more likely distinct than misspelled.
pub(crate) fn nearest_variable<'c>(
    name: &str,
    candidates: impl IntoIterator<Item = &'c str>,
) -> Option<&'c str> {
    let written = folded(name);
    nearest(name, candidates).filter(|candidate| {
        let known = folded(candidate);
        let (short, long) = if written.len() < known.len() {
            (&written, &known)
        } else {
            (&known, &written)
        };
        short.len() == long.len() || !(long.starts_with(short) || long.ends_with(short))
    })
}

/// The one candidate nearest `name`, or `None` when `name` is itself a
/// candidate, no candidate is near or several are equally near. Letter case
/// is ignored. Two names may differ by one edit when the shorter has 3 to 8
/// characters, the most a CDISC variable name has, and by two when it has
/// more, an edit being a character added, left out or replaced, or two
/// neighbours exchanged: `AESTDTC` and `AEENDTC`, two edits apart, are two
/// variables, not one misspelled. The digits must agree, as `TRT01P` and
/// `TRT02P` are two variables as well.
pub(crate) fn nearest<'c>(
    name: &str,
    candidates: impl IntoIterator<Item = &'c str>,
) -> Option<&'c str> {
    let written = folded(name);
    let mut best: Option<(usize, &'c str)> = None;
    let mut tied = false;
    for candidate in candidates {
        if candidate == name {
            return None;
        }
        let known = folded(candidate);
        let limit = match written.len().min(known.len()) {
            0..=2 => 0,
            3..=8 => 1,
            _ => 2,
        };
        if known.len().abs_diff(written.len()) > limit || !digits(&known).eq(digits(&written)) {
            continue;
        }
        let distance = edits(&written, &known);
        if distance > limit {
            continue;
        }
        match best {
            Some((nearest, held)) if nearest == distance => tied |= held != candidate,
            Some((nearest, _)) if nearest < distance => {}
            _ => (best, tied) = (Some((distance, candidate)), false),
        }
    }
    best.filter(|_| !tied).map(|(_, candidate)| candidate)
}

fn folded(name: &str) -> Vec<char> {
    name.chars().map(|c| c.to_ascii_uppercase()).collect()
}

fn digits(name: &[char]) -> impl Iterator<Item = &char> {
    name.iter().filter(|c| c.is_ascii_digit())
}

/// The edits between two names, two neighbours exchanged counting as one.
fn edits(from: &[char], to: &[char]) -> usize {
    let mut before = vec![0; to.len() + 1];
    let mut above: Vec<usize> = (0..=to.len()).collect();
    for (i, &a) in from.iter().enumerate() {
        let mut row = vec![i + 1; to.len() + 1];
        for (j, &b) in to.iter().enumerate() {
            row[j + 1] = (above[j + 1] + 1)
                .min(row[j] + 1)
                .min(above[j] + usize::from(a != b));
            if i > 0 && j > 0 && a == to[j - 1] && b == from[i - 1] {
                row[j + 1] = row[j + 1].min(before[j - 1] + 1);
            }
        }
        before = std::mem::replace(&mut above, row);
    }
    above[to.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    // The seam: the fixtures reach the names a finding suggests, never the
    // ones it leaves out for being tied, far or already known.
    #[test]
    fn the_nearest_name_is_the_one_known_name_within_the_edits_its_length_allows() {
        let dm = ["STUDYID", "USUBJID", "AGE", "AGEU", "TRT01P", "TRT02P"];
        for (written, candidates, nearest_name, case) in [
            ("USUBJD", &dm[..], Some("USUBJID"), "one left out"),
            ("STUDY_ID", &dm, Some("STUDYID"), "one added"),
            ("USUBIJD", &dm, Some("USUBJID"), "two exchanged"),
            ("usubjid", &dm, Some("USUBJID"), "case alone"),
            ("USBJD", &dm, None, "two edits of a short name"),
            ("USBJIDD", &dm, None, "two edits of a variable's name"),
            ("AGEYRS", &dm, None, "three edits"),
            ("AGE", &dm, None, "known as written"),
            ("AGEX", &dm, None, "as near to AGE as to AGEU"),
            ("TRT03P", &dm, None, "other digits"),
            ("AG", &dm, None, "too short to judge"),
            ("AGEX", &["AGE", "AGE"][..], Some("AGE"), "one name twice"),
            ("AGE", &[], None, "nothing known"),
        ] {
            assert_eq!(
                nearest(written, candidates.iter().copied()),
                nearest_name,
                "{case}: {written}"
            );
        }
    }

    // The seam: as above, the names left out for continuing one another.
    #[test]
    fn a_variable_that_continues_another_is_not_suggested_for_it() {
        for (written, candidates, nearest_name) in [
            ("SUBJID", ["STUDYID", "USUBJID"], None),
            ("USUBJID", ["STUDYID", "SUBJID"], None),
            ("AVALC", ["AVAL", "PARAM"], None),
            ("TRTSDT", ["TRTSDTM", "AGE"], None),
            ("USUBJD", ["STUDYID", "USUBJID"], Some("USUBJID")),
            ("usubjid", ["STUDYID", "USUBJID"], Some("USUBJID")),
        ] {
            assert_eq!(
                nearest_variable(written, candidates),
                nearest_name,
                "{written}"
            );
        }
    }
}

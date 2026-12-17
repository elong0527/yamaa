//! Authored TSV fixture tables. A table is a header line naming its columns,
//! then one case per line, with one tab between fields.

/// Panics, at the caller, when the header is not `columns`, when a line has
/// another number of fields, or when the table holds other than `count`
/// cases, so a truncated or emptied table fails instead of passing with no
/// cases.
#[track_caller]
pub fn cases<'a, const N: usize>(
    table: &'a str,
    columns: [&str; N],
    count: usize,
) -> Vec<[&'a str; N]> {
    let mut lines = table.lines();
    let header: Vec<_> = lines.next().unwrap_or_default().split('\t').collect();
    assert_eq!(header, columns, "the fixture's header");
    let mut cases = Vec::new();
    for (index, line) in lines.enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        match <[&str; N]>::try_from(fields) {
            Ok(case) => cases.push(case),
            Err(fields) => panic!(
                "the fixture's line {} has {} fields where its header names {N}: {line:?}",
                index + 2,
                fields.len(),
            ),
        }
    }
    assert_eq!(cases.len(), count, "the fixture's case count");
    cases
}

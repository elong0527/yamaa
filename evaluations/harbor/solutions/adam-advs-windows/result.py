# Reference solution for the yamaa benchmark adam-advs-windows (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

import csv
from collections import OrderedDict

INPUT_DIR = "/app/input"
OUTPUT_PATH = "/app/output/advs.csv"

COLUMNS = [
    "STUDYID", "USUBJID", "ASEQ", "PARAMCD", "PARAM", "VSSEQ", "VISIT",
    "VISITNUM", "ADT", "ADY", "AVAL", "AVISIT", "AVISITN", "DTYPE",
    "ANL01FL",
]

PARAMS = {"SYSBP": "Systolic Blood Pressure (mmHg)"}

AVISITN = {
    "SCREENING": -1,
    "BASELINE": 0,
    "WEEK 2": 2,
    "WEEK 4": 4,
    "POST-TREATMENT": 99,
}

EXPECTED_VISITS = ["SCREENING", "BASELINE", "WEEK 2", "WEEK 4"]


def window_for(ady):
    """Analysis visit whose window holds the study day, or None."""
    if ady is None:
        return None
    if ady < 0:
        return "SCREENING"
    if ady == 1:
        return "BASELINE"
    if 2 <= ady <= 21:
        return "WEEK 2"
    if 22 <= ady <= 42:
        return "WEEK 4"
    if ady >= 43:
        return "POST-TREATMENT"
    return None


def to_int(text):
    text = (text or "").strip()
    if text == "":
        return None
    return int(float(text))


def to_num_text(text):
    text = (text or "").strip()
    if text == "":
        return ""
    value = float(text)
    if value == int(value):
        return str(int(value))
    return repr(value)


def read_csv(path):
    with open(path, newline="") as handle:
        return list(csv.DictReader(handle))


def main():
    sv_rows = read_csv(INPUT_DIR + "/sv.csv")
    vs_rows = read_csv(INPUT_DIR + "/vs.csv")

    # Planned visits per subject from SV (visit name -> visit number).
    planned = OrderedDict()
    for row in sv_rows:
        subject = row["USUBJID"]
        planned.setdefault(subject, OrderedDict())
        if row["VISIT"] in EXPECTED_VISITS:
            planned[subject][row["VISIT"]] = to_int(row["VISITNUM"])

    records = []
    covered = set()  # (subject, parameter, analysis visit) with a record
    for row in vs_rows:
        subject = row["USUBJID"]
        ady = to_int(row["VSDY"])
        avisit = window_for(ady)
        seq = to_int(row["VSSEQ"])
        if avisit is not None:
            covered.add((subject, row["VSTESTCD"], avisit))
        records.append(OrderedDict([
            ("STUDYID", row["STUDYID"]),
            ("USUBJID", subject),
            ("ASEQ", None),
            ("PARAMCD", row["VSTESTCD"]),
            ("PARAM", PARAMS.get(row["VSTESTCD"], "")),
            ("VSSEQ", seq),
            ("VISIT", row["VISIT"]),
            # An unscheduled visit's number is a decimal, such as 2.01.
            ("VISITNUM", to_num_text(row["VISITNUM"])),
            ("ADT", (row["VSDTC"] or "").strip()),
            ("ADY", ady),
            ("AVAL", to_num_text(row["VSSTRESN"])),
            ("AVISIT", avisit or ""),
            ("AVISITN", AVISITN[avisit] if avisit else None),
            ("DTYPE", ""),
            ("ANL01FL", ""),
        ]))

    # ANL01FL: earliest by study day, lower VSSEQ breaks a tie, per
    # study/subject/parameter/analysis visit. Records with no study day
    # (hence no window) never take the flag.
    best = {}
    for rec in records:
        if rec["ADY"] is None or rec["AVISIT"] == "":
            continue
        key = (rec["STUDYID"], rec["USUBJID"], rec["PARAMCD"], rec["AVISIT"])
        rank = (rec["ADY"], rec["VSSEQ"])
        if key not in best or rank < best[key][0]:
            best[key] = (rank, rec)
    for _, rec in best.values():
        rec["ANL01FL"] = "Y"

    # Expected (PHANTOM) records for planned visits whose window holds no
    # measured SYSBP study day for the subject. They have no source record,
    # so no VSSEQ.
    for subject, visits in planned.items():
        for name, num in visits.items():
            if (subject, "SYSBP", name) in covered:
                continue
            records.append(OrderedDict([
                ("STUDYID", next(
                    r["STUDYID"] for r in sv_rows if r["USUBJID"] == subject)),
                ("USUBJID", subject),
                ("ASEQ", None),
                ("PARAMCD", "SYSBP"),
                ("PARAM", PARAMS["SYSBP"]),
                ("VSSEQ", None),
                ("VISIT", name),
                ("VISITNUM", num),
                ("ADT", ""),
                ("ADY", None),
                ("AVAL", ""),
                ("AVISIT", name),
                ("AVISITN", AVISITN[name]),
                ("DTYPE", "PHANTOM"),
                ("ANL01FL", ""),
            ]))

    # ASEQ numbers each subject's records from 1 by PARAMCD, then VISITNUM,
    # then VSSEQ, with an expected record after a collected record of the
    # same VISITNUM.
    def order(rec):
        return (
            rec["STUDYID"], rec["USUBJID"], rec["PARAMCD"],
            float(rec["VISITNUM"]), rec["VSSEQ"] is None, rec["VSSEQ"] or 0,
        )

    output = sorted(records, key=order)
    counters = {}
    for rec in output:
        key = (rec["STUDYID"], rec["USUBJID"])
        counters[key] = counters.get(key, 0) + 1
        rec["ASEQ"] = counters[key]

    with open(OUTPUT_PATH, "w", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow(COLUMNS)
        for rec in output:
            writer.writerow([
                "" if rec[col] is None else rec[col] for col in COLUMNS
            ])


if __name__ == "__main__":
    main()

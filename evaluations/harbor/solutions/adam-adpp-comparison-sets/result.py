# Reference solution for the yamaa benchmark adam-adpp-comparison-sets (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

"""Build ADPP from PP, ADSL, and COMPARE.

One record per subject, parameter, and period. The period is the one whose
ADSL start and end dates hold the date of the dose the profile follows, and
TRTA the treatment ADSL records as given in it. ANL01FL / ANL02FL mark
the records used by comparison 1 / comparison 2: a record is used when
its treatment is one of the comparison's two treatments, its own AVAL
is evaluable (present and greater than zero), and the same subject has
an evaluable AVAL for the same parameter under the comparison's other
treatment.
"""

import csv

INPUT_DIR = "/app/input"
OUTPUT_DIR = "/app/output"


def read_csv(name):
    with open(f"{INPUT_DIR}/{name}", newline="") as f:
        return list(csv.DictReader(f))


def evaluable(value):
    if value is None or value == "":
        return False
    return float(value) > 0


PARAM = {"CMAX": "Max Conc (ng/mL)", "AUCIFO": "AUC Infinity Obs (h*ng/mL)"}


def period_of(subject, day):
    """The period whose start and end dates hold the day, and its treatment."""
    for number in (1, 2, 3):
        start = subject[f"AP{number:02d}SDT"]
        end = subject[f"AP{number:02d}EDT"]
        if start and end and start <= day <= end:
            return number, subject[f"TRT{number:02d}A"]
    raise ValueError(f"{subject['USUBJID']}: no period holds {day}")


def main():
    pp = read_csv("pp.csv")
    adsl = read_csv("adsl.csv")
    compare = read_csv("compare.csv")

    subjects = {row["USUBJID"]: row for row in adsl}
    raw = []
    for row in pp:
        subject = subjects[row["USUBJID"]]
        # ISO 8601 dates compare as text.
        aperiod, trta = period_of(subject, row["PPRFTDTC"][:10])
        raw.append(
            {
                "STUDYID": row["STUDYID"],
                "USUBJID": row["USUBJID"],
                "PARAMCD": row["PPTESTCD"],
                "PARAM": PARAM[row["PPTESTCD"]],
                "APERIOD": str(aperiod),
                "TRTA": trta,
                "TRTSEQP": subject["TRTSEQP"],
                "AVAL": row["PPSTRESN"],
            }
        )
    comparisons = {
        int(row["COMPNO"]): (row["TESTTRT"], row["REFTRT"]) for row in compare
    }

    # Evaluable (subject, parameter, treatment) combinations present.
    evaluable_keys = set()
    for row in raw:
        if evaluable(row["AVAL"]):
            evaluable_keys.add((row["USUBJID"], row["PARAMCD"], row["TRTA"]))

    def used(row, compno):
        test, ref = comparisons[compno]
        if row["TRTA"] not in (test, ref):
            return False
        if not evaluable(row["AVAL"]):
            return False
        other = ref if row["TRTA"] == test else test
        return (row["USUBJID"], row["PARAMCD"], other) in evaluable_keys

    columns = [
        "STUDYID", "USUBJID", "PARAMCD", "PARAM", "APERIOD", "TRTA",
        "TRTSEQP", "AVAL", "ANL01FL", "ANL02FL",
    ]
    with open(f"{OUTPUT_DIR}/adpp.csv", "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=columns)
        writer.writeheader()
        for row in raw:
            writer.writerow({
                "STUDYID": row["STUDYID"],
                "USUBJID": row["USUBJID"],
                "PARAMCD": row["PARAMCD"],
                "PARAM": row["PARAM"],
                "APERIOD": row["APERIOD"],
                "TRTA": row["TRTA"],
                "TRTSEQP": row["TRTSEQP"],
                "AVAL": row["AVAL"],
                "ANL01FL": "Y" if used(row, 1) else "",
                "ANL02FL": "Y" if used(row, 2) else "",
            })


if __name__ == "__main__":
    main()

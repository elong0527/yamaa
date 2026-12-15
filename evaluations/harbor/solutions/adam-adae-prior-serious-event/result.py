# Reference solution for the yamaa benchmark adam-adae-prior-serious-event (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

from pathlib import Path

import polars as pl

ae = pl.read_csv("/app/input/ae.csv", infer_schema=False).with_columns(
    pl.col("AESEQ").cast(pl.Int64)
)

records = []
for _, group in ae.group_by("USUBJID", maintain_order=True):
    # A subject's events in start-date order, AESEQ ordering a same-day tie.
    rows = sorted(group.to_dicts(), key=lambda r: (r["AESTDTC"] or "", r["AESEQ"]))
    serious = [r for r in rows if r["AESER"] == "Y"]
    first = serious[0] if serious else None
    last_serious = None
    previous = None
    for row in rows:
        # Only an explicit N receives prior and first serious-event fields.
        is_nonserious = row["AESER"] == "N"
        records.append(
            {
                "STUDYID": row["STUDYID"],
                "USUBJID": row["USUBJID"],
                "AESEQ": row["AESEQ"],
                "AEDECOD": row["AEDECOD"],
                "AESER": row["AESER"],
                "ASTDT": row["AESTDTC"],
                "PRIOR_SAEFL": "Y"
                if is_nonserious and last_serious is not None
                else None,
                "PRIOR_SAEDECOD": last_serious["AEDECOD"]
                if is_nonserious and last_serious
                else None,
                "PRIOR_SAESEQ": last_serious["AESEQ"]
                if is_nonserious and last_serious
                else None,
                "FIRST_SAEDECOD": first["AEDECOD"] if is_nonserious and first else None,
                "FIRST_SAESEQ": first["AESEQ"] if is_nonserious and first else None,
                "PREV_AEDECOD": previous["AEDECOD"] if previous else None,
            }
        )
        if row["AESER"] == "Y":
            last_serious = row
        previous = row

adae = pl.DataFrame(
    records,
    schema={
        "STUDYID": pl.String,
        "USUBJID": pl.String,
        "AESEQ": pl.Int64,
        "AEDECOD": pl.String,
        "AESER": pl.String,
        "ASTDT": pl.String,
        "PRIOR_SAEFL": pl.String,
        "PRIOR_SAEDECOD": pl.String,
        "PRIOR_SAESEQ": pl.Int64,
        "FIRST_SAEDECOD": pl.String,
        "FIRST_SAESEQ": pl.Int64,
        "PREV_AEDECOD": pl.String,
    },
)

Path("/app/output").mkdir(exist_ok=True)
adae.write_csv("/app/output/adae.csv")

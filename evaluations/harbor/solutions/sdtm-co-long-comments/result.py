# Reference solution for the yamaa benchmark sdtm-co-long-comments (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

"""Build the SDTM CO (Comments) domain from CO_RAW.

One record per subject per collected comment number. The comment text is
split into pieces of at most 200 characters, each ending after the last
whole word that fits: COVAL, COVAL1 and COVAL2.
A blank comment gives no record. COSEQ keeps the collected comment number.
"""

from pathlib import Path

import pandas as pd

INPUT_DIR = Path("/app/input")
OUTPUT_DIR = Path("/app/output")

PIECE = 200
COLUMNS = ["STUDYID", "DOMAIN", "USUBJID", "COSEQ", "COVAL", "COVAL1", "COVAL2"]


def split_comment(text, limit=PIECE):
    """Split text into pieces of at most `limit` characters between words.

    A piece ends after the last word that ends within its first `limit`
    characters; the whitespace at the break belongs to neither piece. A word
    longer than `limit` is cut after `limit` characters.
    """
    pieces = []
    rest = text
    while len(rest) > limit:
        end = 0
        for k in range(limit, 0, -1):
            if not rest[k - 1].isspace() and rest[k].isspace():
                end = k
                break
        if end == 0:
            end = limit
        pieces.append(rest[:end])
        rest = rest[end:].lstrip()
    if rest:
        pieces.append(rest)
    return pieces


def main() -> None:
    raw = pd.read_csv(
        INPUT_DIR / "co_raw.csv",
        dtype=str,
        keep_default_na=False,
        na_values=[],
        encoding="utf-8",
    )

    records = []
    for row in raw.itertuples(index=False):
        comment = row.COMMENT if isinstance(row.COMMENT, str) else ""
        # A comment left blank (empty or only whitespace) gives no CO record.
        if comment.strip() == "":
            continue

        pieces = split_comment(comment)
        if len(pieces) > 3:
            raise ValueError(
                f"Comment for {row.USUBJID} COSEQ {row.COSEQ} needs "
                f"{len(pieces)} pieces, more than COVAL-COVAL2 can hold"
            )
        pieces += [""] * (3 - len(pieces))

        records.append(
            {
                "DOMAIN": "CO",
                "STUDYID": row.STUDYID,
                "USUBJID": row.USUBJID,
                "COSEQ": int(str(row.COSEQ).strip()),
                "COVAL": pieces[0],
                "COVAL1": pieces[1] if pieces[1] != "" else None,
                "COVAL2": pieces[2] if pieces[2] != "" else None,
            }
        )

    co = pd.DataFrame.from_records(records, columns=COLUMNS)
    co["COSEQ"] = co["COSEQ"].astype("Int64")
    co = co.sort_values(["STUDYID", "USUBJID", "COSEQ"], kind="stable")
    co = co.reset_index(drop=True)

    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
    co.to_csv(OUTPUT_DIR / "co.csv", index=False, encoding="utf-8")


if __name__ == "__main__":
    main()

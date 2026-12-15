# Reference solution for the yamaa benchmark adam-adae-protocol-review (Python track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

"""Build ADAE from AE with protocol-review flags (ADaM)."""

import csv
from datetime import date, datetime

INPUT_CSV = "/app/input/ae.csv"
OUTPUT_CSV = "/app/output/adae.csv"

COLUMNS = ["STUDYID", "USUBJID", "AESEQ", "AESPID", "ASTDT", "ASTDTM", "REVIEWFL"]

WINDOW_OPENS = datetime(2025, 1, 1, 9, 30)
WINDOW_LAST_DAY = date(2025, 1, 31)


def parse_start(text):
    """Return (date, datetime or None) of an ISO 8601 date or date and time."""
    if not text:
        return None, None
    try:
        if "T" in text:
            moment = datetime.fromisoformat(text)
            return moment.date(), moment
        return date.fromisoformat(text), None
    except ValueError:
        return None, None


def in_window(start_date, start_moment):
    if start_date is None:
        return False
    if start_date == WINDOW_OPENS.date():
        # On the opening day only a collected time can place the start.
        return start_moment is not None and start_moment >= WINDOW_OPENS
    return WINDOW_OPENS.date() < start_date <= WINDOW_LAST_DAY


def main():
    with open(INPUT_CSV, newline="") as f:
        rows = list(csv.DictReader(f))

    out_rows = []
    for row in rows:
        start_date, start_moment = parse_start((row.get("AESTDTC") or "").strip())
        aespid = row.get("AESPID") or ""
        temperature = (row.get("MAXTEMP") or "").strip()

        log_ok = aespid.startswith("INF_")
        fever = False
        if temperature:
            try:
                fever = float(temperature) >= 38.0
            except ValueError:
                fever = False

        window_ok = in_window(start_date, start_moment)
        reviewfl = "Y" if (window_ok and log_ok and fever) else "N"

        out_rows.append(
            {
                "STUDYID": row.get("STUDYID", ""),
                "USUBJID": row.get("USUBJID", ""),
                "AESEQ": row.get("AESEQ", ""),
                "AESPID": aespid,
                "ASTDT": start_date.isoformat() if start_date else "",
                "ASTDTM": start_moment.strftime("%Y-%m-%dT%H:%M:%S")
                if start_moment
                else "",
                "REVIEWFL": reviewfl,
            }
        )

    with open(OUTPUT_CSV, "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=COLUMNS)
        writer.writeheader()
        writer.writerows(out_rows)


if __name__ == "__main__":
    main()

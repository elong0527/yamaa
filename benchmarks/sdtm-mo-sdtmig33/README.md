# Standardize morphology results with SDTMIG 3.3

Goal: Preserve the collected cell type result and report its standardized
form in the morphology domain.

Input: Cell type findings and collection dates from a morphology form.

Variables:

- `MOSEQ` identifies a finding within a subject.
- `MOTESTCD` and `MOTEST` identify the cell type assessment.
- `MOORRES` retains the collected result.
- `MOSTRESC` reports the standardized cell type: `SMALL CELL` for a
  collected `small cell` and `NON-SMALL CELL` for `non-small cell`.
- `MODTC` retains the collection date.

Note: `project.yaml` declares SDTMIG 3.3, the last guide version with the
morphology domain: SDTMIG 3.4 decommissioned it, and a study on 3.4 records
these findings in other domains. The data-definition document records that
guide and points to the SAS Transport version 5 dataset.

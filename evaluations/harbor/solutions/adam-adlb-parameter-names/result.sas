/* opensas reference solution for the yamaa benchmark adam-adlb-parameter-names.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data lb;
  length STUDYID USUBJID LBTESTCD VISIT $1024;
  infile "/app/input/lb.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. LBSEQ LBTESTCD : $char1024.
    LBSTRESN VISITNUM VISIT : $char1024. LBDY;
run;

data result;
  set lb;
  length PARAMCD $8 PARAM $40 AVISIT $20;
  PARAMCD = LBTESTCD;
  if LBTESTCD = 'ALT' then PARAM = 'Alanine Aminotransferase (U/L)';
  else if LBTESTCD = 'AST' then PARAM = 'Aspartate Aminotransferase (U/L)';
  ADY = LBDY;
  /* A scheduled visit has a whole visit number and keeps it; an unscheduled
     visit takes the analysis visit whose study-day window holds it. */
  if VISITNUM = floor(VISITNUM) and not missing(VISITNUM) then
    AVISITN = VISITNUM;
  else if not missing(ADY) and ADY <= 1 then AVISITN = 1;
  else if not missing(ADY) and 2 <= ADY <= 21 then AVISITN = 2;
  else AVISITN = 99;
  if AVISITN = 1 then AVISIT = 'Baseline';
  else if AVISITN = 2 then AVISIT = 'Week 2';
  else if AVISITN = 99 then AVISIT = 'Unscheduled';
  AVAL = LBSTRESN;
run;
proc sql;
  create table final as select STUDYID, USUBJID, LBSEQ, PARAMCD, PARAM,
    VISITNUM, VISIT, ADY, AVISITN, AVISIT, AVAL
    from result;
quit;
proc export data=final outfile="/app/output/adlb.csv" dbms=csv replace; run;

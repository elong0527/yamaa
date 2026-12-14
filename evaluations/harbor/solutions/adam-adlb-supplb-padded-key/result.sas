/* opensas reference solution for the yamaa benchmark adam-adlb-supplb-padded-key.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data lb;
  length STUDYID DOMAIN USUBJID LBTESTCD LBTEST LBSTRESU $1024;
  infile "/app/input/lb.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. DOMAIN : $char1024. USUBJID : $char1024. LBSEQ
        LBTESTCD : $char1024. LBTEST : $char1024. LBSTRESN LBSTRESU : $char1024.;
  ORD = _n_;
run;

data supplb;
  length STUDYID RDOMAIN USUBJID IDVAR IDVARVAL QNAM QLABEL QVAL QORIG QEVAL $1024;
  infile "/app/input/supplb.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. RDOMAIN : $char1024. USUBJID : $char1024.
        IDVAR : $char1024. IDVARVAL : $char1024. QNAM : $char1024.
        QLABEL : $char1024. QVAL : $char1024. QORIG : $char1024.
        QEVAL : $char1024.;
  /* IDVARVAL is the LBSEQ as text, sometimes padded with leading blanks,
     so it is read as a number. */
  if RDOMAIN = 'LB' and IDVAR = 'LBSEQ';
  IDSEQ = input(strip(IDVARVAL), best32.);
run;

/* One qualifier of each name per laboratory record. */
proc sort data=supplb out=qsorted; by STUDYID USUBJID IDSEQ QNAM; run;
data _null_;
  set qsorted;
  by STUDYID USUBJID IDSEQ QNAM;
  if not (first.QNAM and last.QNAM) then abort;
run;

data clsig;
  set supplb;
  if QNAM = 'LBCLSIG';
  keep STUDYID USUBJID IDSEQ QVAL;
run;

data comm;
  set supplb;
  if QNAM = 'LBCOMM';
  keep STUDYID USUBJID IDSEQ QVAL;
run;

proc sql;
  create table result as
  select a.STUDYID, a.USUBJID, a.LBSEQ, a.LBTESTCD as PARAMCD,
         a.LBSTRESN as AVAL, c.QVAL as LBCLSIG, m.QVAL as LBCOMM, a.ORD
  from lb as a
    left join clsig as c
      on a.STUDYID = c.STUDYID and a.USUBJID = c.USUBJID and a.LBSEQ = c.IDSEQ
    left join comm as m
      on a.STUDYID = m.STUDYID and a.USUBJID = m.USUBJID and a.LBSEQ = m.IDSEQ
  order by a.ORD;
quit;

proc export data=result(keep=STUDYID USUBJID LBSEQ PARAMCD AVAL LBCLSIG LBCOMM) outfile="/app/output/adlb.csv" dbms=csv replace; run;

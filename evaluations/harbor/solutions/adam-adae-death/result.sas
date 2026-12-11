/* opensas reference solution for the yamaa benchmark adam-adae-death.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data ae;
  length STUDYID USUBJID AEDECOD AEOUT AESTDTC AEENDTC $1024;
  infile "/app/input/ae.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. AESEQ AEDECOD : $char1024. AEOUT : $char1024. AESTDTC : $char1024. AEENDTC : $char1024.;
run;

data dm;
  length STUDYID USUBJID DTHDTC $1024;
  infile "/app/input/dm.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. DTHDTC : $char1024.;
run;

proc sort data=ae(where=(AEOUT='FATAL')) out=fatal; by STUDYID USUBJID descending AESTDTC descending AESEQ; run;
data latest; set fatal; by STUDYID USUBJID; if first.USUBJID; run;
proc sql;
  create table result as select a.*,a.AESTDTC as ASTDT,case when not missing(b.USUBJID) or not missing(c.DTHDTC) then 'Y' else '' end as DTHFL,
  b.AEDECOD as DTHCAUS,case when not missing(c.DTHDTC) then c.DTHDTC else b.AEENDTC end as DTHDT
  from ae as a left join latest as b on a.STUDYID=b.STUDYID and a.USUBJID=b.USUBJID left join dm as c on a.STUDYID=c.STUDYID and a.USUBJID=c.USUBJID;
quit;

proc sql;
  create table final as select STUDYID, USUBJID, AESEQ, AEDECOD, ASTDT, DTHFL, DTHCAUS, DTHDT from result;
quit;
proc export data=final outfile="/app/output/adae.csv" dbms=csv replace; run;

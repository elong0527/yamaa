/* opensas reference solution for the yamaa benchmark adam-adae-prior-serious-event.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data ae;
  length STUDYID USUBJID AEDECOD AESER AESTDTC $1024;
  infile "/app/input/ae.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. AESEQ AEDECOD : $char1024. AESER : $char1024. AESTDTC : $char1024.;
  length ASTDT $10;
  ASTDT=AESTDTC;
  astdtn=input(AESTDTC,yymmdd10.);
run;

/* A subject's events in start-date order, AESEQ ordering a same-day tie. */
proc sort data=ae(where=(AESER='Y')) out=serious; by STUDYID USUBJID astdtn AESEQ; run;
data firsts; set serious; by STUDYID USUBJID; if first.USUBJID; run;
proc sql; create table joined as select a.*,b.AEDECOD as firstterm,b.AESEQ as firstseq from ae as a left join firsts as b on a.STUDYID=b.STUDYID and a.USUBJID=b.USUBJID; quit;
proc sort data=joined; by STUDYID USUBJID astdtn AESEQ; run;
data result;
  length PRSAEFL $1 PRSAEDCD FSAEDCD PRVAEDCD lastterm prevterm $1024;
  retain lastterm lastseq prevterm;
  set joined; by STUDYID USUBJID;
  if first.USUBJID then do; lastterm=''; lastseq=.; prevterm=''; end;
  PRVAEDCD=prevterm;
  /* Only a non-serious event carries the prior and first serious event. */
  if AESER='N' then do;
    PRSAEDCD=lastterm; PRSAESEQ=lastseq;
    FSAEDCD=firstterm; FSAESEQ=firstseq;
    if not missing(lastseq) then PRSAEFL='Y';
  end;
  if AESER='Y' then do; lastterm=AEDECOD; lastseq=AESEQ; end;
  prevterm=AEDECOD;
run;

proc sql;
  create table final as select STUDYID, USUBJID, AESEQ, AEDECOD, AESER, ASTDT, PRSAEFL, PRSAEDCD, PRSAESEQ, FSAEDCD, FSAESEQ, PRVAEDCD from result;
quit;
proc export data=final outfile="/app/output/adae.csv" dbms=csv replace; run;

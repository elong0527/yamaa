/* opensas reference solution for the yamaa benchmark sdtm-vs-units.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data vs_raw;
  length STUDYID USUBJID VISIT VSTESTCD VSTEST VSORRES VSORRESU VSPERF $1024;
  infile "/app/input/vs_raw.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. VSSEQ VISIT : $char1024. VSTESTCD : $char1024. VSTEST : $char1024. VSORRES : $char1024. VSORRESU : $char1024. VSPERF : $char1024.;
run;

data result; set vs_raw; length DOMAIN $2 VSSTRESC VSSTRESU VSSTAT $1024; DOMAIN='VS'; VSSTRESN=.; VSSTRESC=''; VSSTRESU=''; VSSTAT='';
/* No result and no answer to whether the test was done: no record. */
if missing(VSORRES) and VSPERF ne 'N' then delete;
if missing(VSORRES) then do; VSSTAT='NOT DONE'; VSORRESU=''; end;
else do; VALUE=input(VSORRES,best32.); VSORRES=strip(put(VALUE,best15.)); VSSTRESN=VALUE;
if VSTESTCD='HEIGHT' then VSSTRESU='cm'; else if VSTESTCD='WEIGHT' then do; VSSTRESU='kg'; if VSORRESU='LB' then VSSTRESN=VALUE*0.45359237; end;
else do; VSSTRESU='C'; if VSORRESU='F' then VSSTRESN=(VALUE-32)*5/9; end;
/* Ten decimals, without trailing zeros or a bare decimal point. PUTN
   takes the format as text: opensas v0.7.5 formats put(x, 32.10) with one
   decimal, as if it were 32.1. The variable is blank-padded to its length,
   so the patterns anchor at the end of the stripped value. */
VSSTRESC=strip(putn(VSSTRESN,'32.10'));
if index(VSSTRESC,'.')>0 then do;
  VSSTRESC=prxchange('s/0+$//',1,strip(VSSTRESC));
  VSSTRESC=prxchange('s/\.$//',1,strip(VSSTRESC));
end;
end; run;
proc sql;
  create table final as select STUDYID, DOMAIN, USUBJID, VSSEQ, VISIT, VSTESTCD, VSTEST, VSORRES, VSORRESU, VSSTRESN, VSSTRESC, VSSTRESU, VSSTAT from result;
quit;
proc export data=final outfile="/app/output/vs.csv" dbms=csv replace; run;

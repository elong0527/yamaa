data adsl;
  length STUDYID USUBJID TRTSDT_C TRT01A $200;
  infile '/app/input/adsl.csv' dsd dlm=',' firstobs=2 truncover lrecl=32767;
  input STUDYID : $char200. USUBJID : $char200. TRTSDT_C : $char200.
        TRT01A : $char200.;
  TRTSDT=input(TRTSDT_C, yymmdd10.);
  drop TRTSDT_C;
run;

data lb;
  length STUDYID USUBJID LBTESTCD LBDTC LBSTRESN_C LBSTRESU $200;
  infile '/app/input/lb.csv' dsd dlm=',' firstobs=2 truncover lrecl=32767;
  input STUDYID : $char200. USUBJID : $char200. LBTESTCD : $char200.
        LBDTC : $char200. LBSTRESN_C : $char200. LBSTRESU : $char200.;
  LBSTRESN=input(LBSTRESN_C, ?? best32.);
  drop LBSTRESN_C;
run;

proc sql;
  create table source as
  select l.*, a.TRTSDT, a.TRT01A
  from lb as l
  left join adsl as a
    on l.STUDYID=a.STUDYID and l.USUBJID=a.USUBJID
  where l.LBTESTCD='ALT';
quit;

data derived;
  length PARAMCD $8 PARAM $40;
  set source;
  PARAMCD=LBTESTCD;
  PARAM='Alanine Aminotransferase (U/L)';
  /* ADT is the date part of the collected date and time. */
  ADT=input(substr(LBDTC,1,10), yymmdd10.);
  _TRTSDT=TRTSDT;
  if ADT ne . and _TRTSDT ne . then do;
    if ADT < _TRTSDT then ADY=ADT-_TRTSDT;
    else ADY=ADT-_TRTSDT+1;
  end;
  AVAL=LBSTRESN;
  format ADT yymmdd10.;
run;

/* Baseline: the latest record with a result on or before the first
   treatment date. */
proc sql;
  create table baseline as
  select STUDYID, USUBJID, PARAMCD, max(ADT) as BASEDT
  from derived
  where AVAL is not null and ADT is not null and _TRTSDT is not null
        and ADT <= _TRTSDT
  group by STUDYID, USUBJID, PARAMCD;
quit;

proc sql;
  create table with_basedt as
  select d.*, b.BASEDT
  from derived as d
  left join baseline as b
    on d.STUDYID=b.STUDYID and d.USUBJID=b.USUBJID
       and d.PARAMCD=b.PARAMCD;
quit;

data flagged;
  length ABLFL $1;
  set with_basedt;
  ABLFL=' ';
  if not missing(BASEDT) and ADT=BASEDT and not missing(AVAL) then ABLFL='Y';
run;

/* Change on every record other than the baseline record. */
proc sql;
  create table adlb_joined as
  select d.STUDYID, d.USUBJID, d.PARAMCD, d.PARAM,
         d.ADT format=yymmdd10., d.TRT01A, d.ADY, d.AVAL,
         d.ABLFL, b.AVAL as BASE,
         case when d.ABLFL ne 'Y' and d.AVAL is not null
                   and b.AVAL is not null
              then d.AVAL-b.AVAL else . end as CHG
  from flagged as d
  left join flagged as b
    on d.STUDYID=b.STUDYID and d.USUBJID=b.USUBJID
       and d.PARAMCD=b.PARAMCD and b.ABLFL='Y'
  order by d.STUDYID, d.USUBJID, d.PARAMCD, d.ADT;
quit;

proc sql;
  create table adlb_csv as
  select STUDYID, USUBJID, PARAMCD, PARAM,
         put(ADT,yymmdd10.) as ADT, TRT01A, ADY, AVAL,
         ABLFL, BASE, CHG
  from adlb_joined;
quit;

proc export data=adlb_csv outfile='/app/output/adlb.csv' dbms=csv replace;
run;

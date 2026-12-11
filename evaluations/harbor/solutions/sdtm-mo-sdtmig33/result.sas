proc import datafile='/app/input/morphology.csv' out=morphology dbms=csv replace;
  guessingrows=max;
run;

data mo;
  length STUDYID $200 DOMAIN $2 USUBJID $200 MOSEQ 8 MOTESTCD $8 MOTEST $40 MOORRES $200 MOSTRESC $40 MODTC $10;
  set morphology;
  DOMAIN = 'MO';
  MOSEQ = SEQ;
  MOTESTCD = 'CELLTYPE';
  MOTEST = 'Cell Type';
  MOORRES = RESULT;
  if RESULT = 'small cell' then MOSTRESC = 'SMALL CELL';
  else if RESULT = 'non-small cell' then MOSTRESC = 'NON-SMALL CELL';
  MODTC = put(DATE, yymmdd10.);
  keep STUDYID DOMAIN USUBJID MOSEQ MOTESTCD MOTEST MOORRES MOSTRESC MODTC;
run;

proc export data=mo outfile='/app/output/mo.csv' dbms=csv replace;
run;

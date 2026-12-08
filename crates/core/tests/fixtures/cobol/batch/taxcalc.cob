identification division.
program-id. TaxCalc.
data division.
linkage section.
copy emprec.
procedure division using emp-record.
compute-tax.
    compute emp-tax = emp-salary * 0.2
    *> call 'NOTHING'
    goback.
end program TaxCalc.

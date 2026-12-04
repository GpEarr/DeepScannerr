*> Statements, to be copied into a procedure division.
IF TOTAL > 100
    CALL "Shop-Alert" USING TOTAL
END-IF
:AFTER:

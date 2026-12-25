      * CALL 'MQPUT' in a comment
           EXEC SQL SELECT NAME INTO :WS-NAME FROM T END-EXEC. *> call: embedded SQL
           EXEC CICS WEB OPEN HOST(WS-HOST) END-EXEC. *> call: CICS web support
           CALL 'MQPUT' USING HCONN. *> call: IBM MQ
           CALL 'MYPROG' USING WS-DATA.
           EXEC CICS RETURN END-EXEC.

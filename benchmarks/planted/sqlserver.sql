-- Planted external calls: SQL (SQL Server).
SELECT * FROM OPENROWSET('SQLNCLI', 'Server=legacy.example.com;Trusted_Connection=yes;', 'SELECT id FROM Orders.dbo.Orders'); -- EXPECT database
SELECT id, total FROM [LEGACY01].Orders.dbo.Orders WHERE total > 100; -- EXPECT database
SELECT * FROM OPENQUERY(LEGACY01, 'SELECT id FROM orders'); -- EXPECT database
EXEC sp_addlinkedserver @server = N'LEGACY02', @srvproduct = N'', @provider = N'SQLNCLI', @datasrc = N'legacy2.example.com'; -- EXPECT database
EXEC xp_cmdshell 'bcp Orders.dbo.Orders out C:\export\orders.csv -c -T'; -- EXPECT process
EXEC msdb.dbo.sp_send_dbmail @profile_name = 'Ops', @recipients = 'ops@example.com', @subject = 'Orders export'; -- EXPECT mail
BULK INSERT dbo.Orders FROM '\\files.example.com\exports\orders.csv' WITH (FIELDTERMINATOR = ','); -- EXPECT file_transfer

-- Nothing below talks to anything outside the program.
SELECT id, total FROM dbo.Orders WHERE total > 100;
UPDATE dbo.Orders SET exported = 1 WHERE exported = 0;

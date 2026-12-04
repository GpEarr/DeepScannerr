-- Objects and calls of three dialects.
CREATE TABLE dbo.orders (id int, note varchar(20) DEFAULT 'xp_cmdshell');
CREATE OR REPLACE VIEW open_orders AS SELECT * FROM orders;
GO
CREATE PROCEDURE [dbo].[sync_orders] AS
BEGIN
    EXEC sp_addlinkedserver @server = N'REMOTE', @srvproduct = N'', @provider = N'SQLNCLI', @datasrc = N'sql2.internal';
    EXEC master..xp_cmdshell 'dir c:\';
    SELECT * FROM OPENROWSET('SQLNCLI', 'Server=remote;Uid=sa;Pwd=secret;', 'select 1');
END
GO
/* CREATE TABLE ignored (id int); */
CREATE DATABASE LINK sales CONNECT TO scott IDENTIFIED BY tiger USING 'sales-tns';
CREATE FUNCTION total(a int) RETURNS int AS $$ SELECT 1 $$ LANGUAGE sql;
CREATE TRIGGER audit AFTER INSERT ON orders FOR EACH ROW EXECUTE FUNCTION log_it();
SELECT utl_http.request('http://partner.example.com/ping') FROM dual;

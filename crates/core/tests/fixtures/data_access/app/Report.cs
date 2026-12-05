using System.Data.SqlClient;

public class Report
{
    public void Run(SqlConnection conn, string table)
    {
        var a = new SqlDataAdapter("SELECT id FROM invoices", conn);
        var b = new SqlDataAdapter("SELECT * FROM " + table, conn);
    }
}

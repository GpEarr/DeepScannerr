using System.Diagnostics;
using System.Net.Http;
using Dapper;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;

class Calls
{
    private readonly HttpClient _http = new HttpClient(); // call: System.Net.Http
    private readonly HttpClient _short = new(); // call: System.Net.Http
    private readonly HttpClient _full = new System.Net.Http.HttpClient { Timeout = T }; // call: System.Net.Http

    async Task<int> Run(AppDbContext db, IHttpClientFactory factory)
    {
        Process.Start("git", "status"); // call: Process, SqlClient
        using var connection = new SqlConnection(Text); // call: SqlClient
        var rows = await connection.QueryFirstAsync<Row>("select 1"); // call: Dapper
        var pairs = connection.Query<Dictionary<string, List<int>>>(sql); // call: Dapper
        var body = (await _http.GetStringAsync(url)).Trim(); // call: System.Net.Http
        var named = factory.CreateClient("api"); // call: System.Net.Http
        await db.Orders
            .Where(order => order.Open)
            .ToListAsync(); // call: EF Core
        await using var transaction = await db.Database.BeginTransactionAsync(); // call: EF Core
        await transaction.CommitAsync(); // call: EF Core
        if (rows is null) return await db.SaveChangesAsync(); // call: EF Core
        else SaveChanges(); // call: EF Core
        return await
            SaveChangesAsync(); // call: EF Core
    }

    int Count() => SaveChanges(); // call: EF Core
}

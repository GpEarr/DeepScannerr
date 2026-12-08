using System.Net.Http;
using Sql = System.Data.SqlClient;
using static System.Console;
namespace App.Services
{
    public class Service : IService
    {
        private const string Cs = "Server=db;Database=app;User Id=sa;Password=secret;";
        public async Task Run(string id)
        {
            var client = new HttpClient();
            await client.GetAsync($"https://api.example.com/{id}");
            using var conn = new SqlConnection(Cs);
            HttpClient other = new();
            Process.Start("cmd.exe", "/c dir");
            var v = Environment.GetEnvironmentVariable("API");
            System.Net.WebRequest.Create(url: "http://x");
        }
    }
    interface IService {}
    struct P {}
    enum E { A }
    record R(int X);
}

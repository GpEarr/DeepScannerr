using System.Net.Http;
using Microsoft.EntityFrameworkCore;

interface IStore
{
    Task<int> SaveChangesAsync(CancellationToken token);
    Task<HttpResponseMessage> SendAsync(HttpRequestMessage request);
    string? GetStringAsync(string url);
    byte[] GetByteArrayAsync(string url);
    void Commit();
}

class Store : IStore
{
    public override async Task<int> SaveChangesAsync(CancellationToken token) =>
        await base.SaveChangesAsync(token); // call: EF Core
    Task<HttpResponseMessage> IStore.SendAsync(HttpRequestMessage request) => null;
    void Use()
    {
        var command = new SaveChanges(1);
        var typed = typeof(HttpClient);
        var list = new List<HttpClient>();
    }
}

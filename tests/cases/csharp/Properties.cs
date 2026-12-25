using System.Net.Http;

class Properties
{
    public HttpClient Client { get; } = new(); // call: System.Net.Http
    public Settings Settings { get; } = new();
}

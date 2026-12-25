using System.Net.Http;

class Text
{
    /// <summary>client.GetStringAsync(url)</summary>
    void Run(HttpClient client)
    {
        // client.GetStringAsync(url);
        /* client.GetStringAsync(url);
           client.GetStringAsync(url); */
        var a = "http://example.com"; client.GetStringAsync(a); // call: System.Net.Http
        var b = @"C:\"; client.GetStringAsync(b); // call: System.Net.Http
        var c = """ "/* """; client.GetStringAsync(c); // call: System.Net.Http
        var d = '"'; client.GetStringAsync("//"); // call: System.Net.Http
        var e = $"body: {client.GetStringAsync(a).Result}"; // call: System.Net.Http
        #region Load data
        client.GetStringAsync(a); // call: System.Net.Http
        #endregion
        var f = $"{map["x"]}/*"; client.GetStringAsync(f); // call: System.Net.Http
    }
}

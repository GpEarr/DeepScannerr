class Uses
{
    void Run()
    {
        // This file never names the library: a typical name is enough, a generic one is only possible.
        cache.StringSet("key", "value"); // call: StackExchange.Redis
        server.Info("persistence"); // possible: StackExchange.Redis
        connection.Query("select 1");
    }
}

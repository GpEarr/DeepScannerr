class Other
{
    // Same names as Redis, MailKit and Dapper, in a project that uses none of them.
    void Run() { cache.StringSet("key"); box.GetMessage(1); list.Query("x"); reader.Read(); }
}

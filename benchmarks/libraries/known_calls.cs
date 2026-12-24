using StackExchange.Redis;
class A { async Task F(IDatabase d, ISubscriber s) {
    await d.HashGetAllAsync("k"); // !
    d.SortedSetAdd("k", "m", 1); // !
    s.Publish("c", "m"); // !
    d.LockTake("k", "t", x); // !
} }
// ---
using Amazon.S3;
class A { async Task F(IAmazonS3 s, AmazonS3Client c) {
    var c = new AmazonS3Client(); // !
    await s.PutObjectAsync(r); // !
    await s.ListObjectsV2Async(r); // !
    s.GetPreSignedURL(r); // !
} }
// ---
using Amazon.DynamoDBv2;
class A { async Task F(IAmazonDynamoDB d) {
    await d.BatchWriteItemAsync(r); // !
    await d.QueryAsync(r); // !
} }
// ---
using Azure.Storage.Blobs;
class A { async Task F(BlobContainerClient c, BlobClient b) {
    new BlobServiceClient("s"); // !
    await c.CreateIfNotExistsAsync(); // !
    b.Upload(s); // !
    b.DownloadTo("p"); // !
    c.GetBlobs(); // !
} }
// ---
using MongoDB.Driver;
class A { async Task F(IMongoCollection<X> c) {
    new MongoClient("mongodb://h"); // !
    await c.InsertManyAsync(l); // !
    c.ReplaceOne(f, x); // !
    await c.CountDocumentsAsync(f); // !
    c.Aggregate(p); // !
} }
// ---
using Dapper;
class A { async Task F(IDbConnection c) {
    c.Query<X>("s"); // !
    await c.ExecuteAsync("s"); // !
    c.QueryMultiple("s"); // !
    c.ExecuteScalar<int>("s"); // !
} }
// ---
using Microsoft.EntityFrameworkCore;
class A { async Task F(MyContext db) {
    await db.SaveChangesAsync(); // !
    await db.Users.ToListAsync(); // !
    await db.Users.FirstOrDefaultAsync(x); // !
    db.Database.Migrate(); // !
    await db.Users.ExecuteDeleteAsync(); // !
} }
// ---
using Confluent.Kafka;
class A { async Task F(IProducer<A, B> p, IConsumer<A, B> c) {
    await p.ProduceAsync("t", m); // !
    c.Consume(t); // !
    c.Commit(r); // !
    p.Flush(t); // !
} }
// ---
using RabbitMQ.Client;
class A { async Task F(IChannel c, ConnectionFactory f) {
    await f.CreateConnectionAsync(); // !
    await c.BasicPublishAsync("e", "k", b); // !
    await c.QueueDeclareAsync("q"); // !
} }
// ---
using Octokit;
class A { async Task F(GitHubClient g) {
    await g.Repository.Get("a", "b"); // !
    await g.Issue.Create("a", "b", i); // !
    await g.PullRequest.GetAllForRepository("a", "b"); // !
} }
// ---
using RestSharp;
class A { async Task F(RestClient c) {
    new RestClient("https://a"); // !
    await c.ExecuteAsync(r); // !
    await c.GetAsync<X>(r); // !
    await c.PostJsonAsync("u", b); // !
} }
// ---
using Flurl.Http;
class A { async Task F() {
    await "https://a".GetJsonAsync<X>(); // !
    await u.PostUrlEncodedAsync(d); // !
    await u.DownloadFileAsync("p"); // !
} }
// ---
using MailKit.Net.Smtp;
class A { async Task F(SmtpClient c) {
    await c.ConnectAsync("h", 25); // !
    c.Authenticate("u", "p"); // !
    await c.SendAsync(m); // !
} }
// ---
using Renci.SshNet;
class A { void F(SftpClient s, SshClient c) {
    s.Connect(); // !
    s.UploadFile(f, "p"); // !
    s.ListDirectory("p"); // !
    c.RunCommand("ls"); // !
} }
// ---
using Stripe;
class A { async Task F() {
    var s = new ChargeService(); // !
    await s.CreateAsync(o); // !
    s.Capture("i"); // !
} }
// ---
using Npgsql;
class A { async Task F(NpgsqlConnection c, NpgsqlCommand d) {
    await c.OpenAsync(); // !
    await d.ExecuteReaderAsync(); // !
    c.BeginBinaryImport("COPY"); // !
    await c.WaitAsync(); // !
} }
// ---
using k8s;
class A { async Task F(Kubernetes k) {
    await k.CoreV1.ListNamespacedPodAsync("n"); // !
    await k.AppsV1.PatchNamespacedDeploymentAsync(p, "a", "n"); // !
} }
// ---
using OpenAI.Chat;
class A { async Task F(ChatClient c) {
    await c.CompleteChatAsync(m); // !
    c.CompleteChatStreaming(m); // !
} }
// ---
using LibGit2Sharp;
class A { void F(Repository r) {
    Repository.Clone("u", "p"); // !
    Commands.Fetch(r, "o", s, null, ""); // !
    r.Network.Push(b); // !
} }
// ---
using MQTTnet;
class A { async Task F(IMqttClient c) {
    await c.ConnectAsync(o); // !
    await c.PublishAsync(m); // !
    await c.SubscribeAsync("t"); // !
} }
// ---
using Elastic.Clients.Elasticsearch;
class A { async Task F(ElasticsearchClient c) {
    await c.IndexAsync(d); // !
    await c.SearchAsync<X>(s); // !
    c.Indices.Create("i"); // !
} }
// ---
using Microsoft.Azure.Cosmos;
class A { async Task F(Container c) {
    await c.UpsertItemAsync(i); // !
    c.GetItemQueryIterator<X>("q"); // !
    await c.ReadItemAsync<X>("i", p); // !
} }

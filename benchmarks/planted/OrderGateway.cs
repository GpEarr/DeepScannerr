// Planted external calls: C#.
using System;
using System.Collections.Generic;
using System.Data.SqlClient;
using System.Diagnostics;
using System.Management.Automation;
using System.Management.Automation.Runspaces;
using System.Net.Http;
using System.Net.Mail;
using System.Net.Sockets;
using System.Threading.Tasks;
using Amazon.S3;
using Azure.Storage.Blobs;
using Confluent.Kafka;
using Grpc.Net.Client;
using MongoDB.Driver;
using Npgsql;
using RabbitMQ.Client;
using Renci.SshNet;
using RestSharp;
using StackExchange.Redis;

namespace Example.Orders
{
    public class OrderGateway
    {
        private const string Api = "https://api.example.com";
        private static readonly HttpClient Http = new HttpClient(); // ALLOW @http

        public async Task<string> Orders(string customer)
        {
            return await Http.GetStringAsync($"{Api}/orders/{customer}"); // EXPECT http @http
        }

        public async Task<HttpResponseMessage> Create(HttpContent body)
        {
            return await Http.PostAsync(Api + "/orders", body); // EXPECT http @http
        }

        public async Task<RestResponse> Rates()
        {
            var client = new RestClient("https://rates.example.com"); // EXPECT http @rest
            return await client.ExecuteAsync(new RestRequest("latest")); // ALLOW @rest
        }

        public string Legacy()
        {
            using var client = new System.Net.WebClient(); // ALLOW @webclient
            return client.DownloadString("https://legacy.example.com/status"); // EXPECT http @webclient
        }

        public SqlConnection Store(string connectionString)
        {
            var connection = new SqlConnection(connectionString); // EXPECT database @sql
            connection.Open(); // ALLOW @sql
            return connection;
        }

        public NpgsqlConnection Reporting()
        {
            return new NpgsqlConnection("Host=pg.example.com;Database=orders;Username=report"); // EXPECT database
        }

        public IMongoDatabase Documents()
        {
            return new MongoClient("mongodb://mongo.example.com:27017").GetDatabase("orders"); // EXPECT database
        }

        public IDatabase Cache()
        {
            return ConnectionMultiplexer.Connect("cache.example.com:6379").GetDatabase(); // EXPECT database
        }

        public IProducer<Null, string> Publisher()
        {
            var settings = new ProducerConfig { BootstrapServers = "kafka.example.com:9092" }; // ALLOW @kafka
            return new ProducerBuilder<Null, string>(settings).Build(); // EXPECT queue @kafka
        }

        public IConnection Broker()
        {
            var factory = new ConnectionFactory { HostName = "mq.example.com" }; // ALLOW @amqp
            return factory.CreateConnection(); // EXPECT queue @amqp
        }

        public GrpcChannel Pricing()
        {
            return GrpcChannel.ForAddress("https://pricing.example.com:50051"); // EXPECT rpc
        }

        public TcpClient Probe(string host)
        {
            return new TcpClient(host, 443); // EXPECT socket
        }

        public void Upload(string file)
        {
            using var sftp = new SftpClient("sftp.example.com", "deploy", Environment.GetEnvironmentVariable("SFTP_KEY")); // EXPECT file_transfer @sftp
            sftp.Connect(); // ALLOW @sftp
        }

        public Process Archive(string directory)
        {
            return Process.Start("tar", $"czf /tmp/orders.tgz {directory}"); // EXPECT process
        }

        public void Notify(MailMessage message)
        {
            using var smtp = new SmtpClient("smtp.example.com", 587); // EXPECT mail @smtp
            smtp.Send(message); // ALLOW @smtp
        }

        public AmazonS3Client Invoices()
        {
            return new AmazonS3Client(); // EXPECT cloud
        }

        public BlobServiceClient Blobs(string connectionString)
        {
            return new BlobServiceClient(connectionString); // EXPECT cloud
        }

        public WSManConnectionInfo Remote()
        {
            return new WSManConnectionInfo(new Uri("http://ops.example.com:5985/wsman")); // EXPECT rpc
        }

        // Nothing below talks to anything outside the program.
        public void Local()
        {
            PowerShell.Create().AddCommand("Get-Date").Invoke();
        }

        public string NotExternal(Dictionary<string, string> settings)
        {
            return settings.TryGetValue("name", out var name) ? name.Trim() : string.Empty;
        }
    }
}

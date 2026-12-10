// Trap lines: a test host that serves its requests inside the process. Nothing here is reported.
using System.Net.Http;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Mvc.Testing;
using Microsoft.AspNetCore.TestHost;

namespace Example.Orders.Tests
{
    public class OrderGatewayTests
    {
        private readonly WebApplicationFactory<Program> factory = new WebApplicationFactory<Program>();

        public async Task<string> Orders()
        {
            var client = factory.CreateClient();
            return await client.GetStringAsync("/orders");
        }

        public async Task<HttpResponseMessage> Request(TestServer server)
        {
            var client = server.CreateClient();
            var request = new HttpRequestMessage(HttpMethod.Get, "/orders");
            return await client.SendAsync(request);
        }

        public async Task<HttpResponseMessage> Items()
        {
            var client = factory.CreateClient();
            return await client.GetAsync("items");
        }

        public HttpClient Plain() => new HttpClient();
    }
}

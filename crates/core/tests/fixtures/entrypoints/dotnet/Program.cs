using Hangfire;

var builder = WebApplication.CreateBuilder(args);
var app = builder.Build();

app.MapGet("/orders", () => Results.Ok());
app.MapPost("/orders", OrderHandlers.Create);
RecurringJob.AddOrUpdate("nightly", () => Jobs.Run(), Cron.Daily);
app.Run();

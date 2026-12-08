use std::path::Path;

use deepscannerr_core::scan;

/// The entrypoints of one of the sample projects, one line each:
/// `file:line kind name | marker -> function (file:line)`.
fn entrypoints(project: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/entrypoints")
        .join(project);
    scan(&root)
        .unwrap()
        .entrypoints
        .iter()
        .map(|entrypoint| {
            let function = match (
                &entrypoint.function,
                &entrypoint.function_file,
                entrypoint.function_line,
            ) {
                (Some(function), Some(file), Some(line)) => {
                    format!(" -> {function} ({file}:{line})")
                }
                _ => String::new(),
            };
            format!(
                "{}:{} {} {} | {}{function}",
                entrypoint.file,
                entrypoint.line,
                entrypoint.kind.name(),
                entrypoint.name.as_deref().unwrap_or("-"),
                entrypoint.marker,
            )
        })
        .collect()
}

/// Flask, FastAPI, Click, Celery, schedule, pika, argparse and Django. A request
/// with a path is not a route: `session.get("/remote", headers)` passes no function.
#[test]
fn python_decorators_and_registrations_are_entrypoints() {
    assert_eq!(
        entrypoints("python"),
        [
            "app.py:15 http_route GET|POST /orders | @flask.Flask.route -> orders (app.py:16)",
            "app.py:20 http_route GET /items/{item_id} | @fastapi.APIRouter.get -> read_item (app.py:21)",
            "app.py:25 cli_command init-db | @click.command -> init_db (app.py:27)",
            "app.py:31 queue_consumer invoices.send | @celery.shared_task -> send_invoice (app.py:32)",
            "app.py:54 http_route /health | flask.Flask.add_url_rule -> health (app.py:44)",
            r#"app.py:55 scheduled_job every().day.at("02:00") | schedule.every().day.at().do -> nightly (app.py:36)"#,
            "app.py:57 queue_consumer orders | channel.basic_consume -> on_message (app.py:40)",
            "app.py:61 cli_command export | commands.add_parser",
            r#"app.py:63 main - | if __name__ == "__main__""#,
            "shop/urls.py:6 http_route orders/ | django.urls.path -> order_list (shop/views.py:1)",
            "shop/urls.py:7 http_route orders/<int:pk>/ | django.urls.path",
        ]
    );
}

/// Express, node-cron, BullMQ, Commander, Fastify and Kafka. `axios.get` leaves the
/// program and `client.get('/users', params)` passes no function: neither is a route.
#[test]
fn javascript_registrations_are_entrypoints_when_they_pass_a_function() {
    assert_eq!(
        entrypoints("node"),
        [
            "server.js:1 script - | #!/usr/bin/env node",
            "server.js:16 http_route GET /orders | app.get -> listOrders (handlers.js:1)",
            "server.js:17 http_route POST /orders | router.post -> createOrder (server.js:12)",
            "server.js:18 http_route DELETE /orders/:id | app.delete",
            "server.js:25 scheduled_job 0 * * * * | node-cron.schedule",
            "server.js:26 queue_consumer invoices | bullmq.Worker",
            "server.js:27 cli_command sync | commander.program.command -> runSync (server.js:31)",
            "server.js:28 http_route GET /status | fastify.route -> status (server.js:32)",
            "server.js:29 queue_consumer payments | consumer.subscribe",
        ]
    );
}

#[test]
fn nest_decorators_give_routes_under_the_prefix_of_their_controller() {
    assert_eq!(
        entrypoints("nest"),
        [
            "orders.controller.ts:7 http_route GET /orders | @nestjs/common.Get -> OrdersController.findAll (orders.controller.ts:8)",
            "orders.controller.ts:12 http_route POST /orders/:id/pay | @nestjs/common.Post -> OrdersController.pay (orders.controller.ts:13)",
            "orders.controller.ts:15 scheduled_job 0 0 * * * | @nestjs/schedule.Cron -> OrdersController.nightly (orders.controller.ts:16)",
            "orders.controller.ts:18 queue_consumer order.created | @nestjs/microservices.MessagePattern -> OrdersController.onCreated (orders.controller.ts:19)",
        ]
    );
}

/// A folder in parentheses groups routes and is not part of their path.
#[test]
fn next_routes_are_named_by_the_place_of_their_file() {
    assert_eq!(
        entrypoints("next"),
        [
            "app/(admin)/users/route.ts:1 http_route POST /users | app/**/route -> POST (app/(admin)/users/route.ts:1)",
            "app/orders/[id]/route.ts:1 http_route GET /orders/[id] | app/**/route -> GET (app/orders/[id]/route.ts:1)",
            "app/orders/[id]/route.ts:5 http_route DELETE /orders/[id] | app/**/route -> DELETE (app/orders/[id]/route.ts:5)",
            "pages/api/health.ts:1 http_route /api/health | pages/api/** -> handler (pages/api/health.ts:1)",
        ]
    );
}

/// net/http, Gin, chi, robfig/cron and Cobra. `client.Post("/upload", …, body)` is a
/// request: `body` is no function of the project.
#[test]
fn go_registrations_are_entrypoints() {
    assert_eq!(
        entrypoints("go"),
        [
            "main.go:20 main - | func main -> main (main.go:20)",
            "main.go:21 http_route /orders | net/http.HandleFunc -> listOrders (main.go:12)",
            "main.go:23 http_route GET /orders/{id} | mux.HandleFunc -> listOrders (main.go:12)",
            "main.go:26 http_route GET /items | r.GET -> items (main.go:14)",
            "main.go:27 http_route POST /items | r.POST",
            "main.go:30 http_route GET /users | router.Get -> listOrders (main.go:12)",
            "main.go:33 scheduled_job @hourly | c.AddFunc -> cleanup (main.go:18)",
            "main.go:35 cli_command sync | github.com/spf13/cobra.Command -> runSync (main.go:16)",
        ]
    );
}

/// A name as long as a verb whose first character takes more than one byte, as
/// in a test of the Go repository (`test/fixedbugs/issue27836.dir`), is not a
/// verb and does not stop the scan.
#[test]
fn a_name_that_starts_with_a_wide_character_is_not_a_verb() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("foo.go"),
        "package Þfoo\n\nvar ÞbarV int = 101\n\nfunc Þbar(x int) int {\n\tdefer func() { ÞbarV += 3 }()\n\treturn Þblix(x)\n}\n\nfunc Þblix(x int) int {\n\treturn ÞbarV + x\n}\n",
    )
    .unwrap();
    let found = scan(directory.path()).unwrap();
    let kinds: Vec<_> = found
        .entrypoints
        .iter()
        .map(|entrypoint| entrypoint.kind.name())
        .collect();
    assert!(kinds.is_empty(), "{kinds:?}");
}

/// Spring, JAX-RS, picocli and Spark. The prefix of the class comes before the path
/// of the method.
#[test]
fn java_annotations_give_routes_consumers_jobs_and_commands() {
    assert_eq!(
        entrypoints("java"),
        [
            "OrderController.java:11 http_route GET /api/orders | @GetMapping -> OrderController.list (OrderController.java:11)",
            "OrderController.java:14 http_route POST /api/orders/{id}/pay | @PostMapping -> OrderController.pay (OrderController.java:14)",
            "OrderController.java:17 http_route PUT /api/orders/legacy | @RequestMapping -> OrderController.legacy (OrderController.java:17)",
            "OrderController.java:20 queue_consumer orders.created | @KafkaListener -> OrderController.onCreated (OrderController.java:20)",
            r#"OrderController.java:23 scheduled_job cron = "0 0 2 * * *" | @Scheduled -> OrderController.nightly (OrderController.java:23)"#,
            "OrderController.java:26 main - | static void main -> OrderController.main (OrderController.java:26)",
            "OrderController.java:27 http_route GET /ping | Spark.get",
            "Resource.java:9 http_route GET /customers/{id} | @GET -> Resource.get (Resource.java:9)",
            "Resource.java:13 http_route POST /customers | @POST -> Resource.create (Resource.java:13)",
            "SyncCommand.java:5 cli_command sync | @Command -> SyncCommand.run (SyncCommand.java:7)",
        ]
    );
}

/// ASP.NET controllers and minimal APIs, Azure Functions, Hangfire and
/// CommandLineParser. `[controller]` in a route is the name of the controller.
#[test]
fn dotnet_attributes_and_minimal_apis_are_entrypoints() {
    assert_eq!(
        entrypoints("dotnet"),
        [
            "ExportOptions.cs:5 cli_command export | [Verb]",
            "ExportOptions.cs:14 main - | static Main -> Tool.Main (ExportOptions.cs:14)",
            "OrdersController.cs:9 http_route GET /api/Orders | [HttpGet] -> OrdersController.List (OrdersController.cs:9)",
            "OrdersController.cs:12 http_route POST /api/Orders/{id}/pay | [HttpPost] -> OrdersController.Pay (OrdersController.cs:12)",
            "OrdersController.cs:15 scheduled_job 0 0 2 * * * | [Function] -> OrdersController.Nightly (OrdersController.cs:15)",
            "OrdersController.cs:18 queue_consumer invoices | [Function] -> OrdersController.OnInvoice (OrdersController.cs:18)",
            "Program.cs:3 main - | top-level statements",
            "Program.cs:6 http_route GET /orders | app.MapGet",
            "Program.cs:7 http_route POST /orders | app.MapPost",
            "Program.cs:8 scheduled_job nightly | RecurringJob.AddOrUpdate",
        ]
    );
}

/// Actix attributes, axum and Actix routers, and one command for each variant of an
/// enum that derives `Subcommand`.
#[test]
fn rust_attributes_routers_and_clap_commands_are_entrypoints() {
    assert_eq!(
        entrypoints("rust"),
        [
            "web.rs:15 cli_command scan | #[derive(Subcommand)]",
            "web.rs:19 cli_command check-policy | #[derive(Subcommand)]",
            "web.rs:20 cli_command list-all | #[derive(Subcommand)]",
            "web.rs:23 http_route GET /health | #[get] -> health (web.rs:24)",
            "web.rs:34 http_route GET /orders | axum::Router::route -> list (web.rs:28)",
            "web.rs:34 http_route POST /orders | axum::Router::route -> create (web.rs:29)",
            "web.rs:35 http_route POST /orders/{id} | axum::Router::route()::route -> create (web.rs:29)",
            "web.rs:39 http_route GET /index | actix_web::App::route -> index (web.rs:30)",
            "web.rs:43 main - | fn main -> main (web.rs:43)",
        ]
    );
}

#[test]
fn scripts_procedures_and_triggers_are_entrypoints() {
    assert_eq!(
        entrypoints("scripts"),
        [
            "backup.sh:1 script - | script",
            "export.ps1:1 script - | script",
            "report.py:1 script - | #!/usr/bin/env python3",
            "schema.sql:3 stored_procedure CLOSE_ORDERS | procedure -> CLOSE_ORDERS (schema.sql:3)",
            "schema.sql:8 trigger ORDERS_AUDIT | trigger -> ORDERS_AUDIT (schema.sql:8)",
        ]
    );
}

/// A router mounted under a prefix in another place: in the same file, from
/// another file, and mounted in turn under another (Express).
#[test]
fn express_routes_are_given_the_prefix_they_are_mounted_under() {
    assert_eq!(
        entrypoints("mounts/node"),
        [
            "app.js:6 http_route GET /api/ping | api.get -> ping (app.js:11)",
            "app.js:10 http_route GET / | app.get -> home (app.js:12)",
            "routes/admin.js:3 http_route DELETE /users/admin/:id | router.delete -> remove (routes/admin.js:4)",
            "routes/orders.js:3 http_route POST /orders | router.post -> create (routes/orders.js:4)",
            "routes/users.js:4 http_route GET /users/:id | router.get -> show (routes/users.js:6)",
        ]
    );
}

/// FastAPI adds the prefix of `include_router` to the one the router gives
/// itself; in Flask the prefix of `register_blueprint` takes its place; a
/// Django `include` gives its path to the routes of the module.
#[test]
fn python_routes_are_given_the_prefix_they_are_included_under() {
    assert_eq!(
        entrypoints("mounts/python"),
        [
            "app/routers/users.py:6 http_route GET /users/items/{item_id} | @fastapi.APIRouter.get -> read_item (app/routers/users.py:7)",
            "blog/views.py:6 http_route /v1/post | @flask.Blueprint.route -> post (blog/views.py:7)",
            "orders/urls.py:6 http_route /api/list | django.urls.path -> order_list (orders/views.py:1)",
        ]
    );
}

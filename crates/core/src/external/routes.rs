//! The lines of a file where a web framework is told which code answers a
//! route: a decorator, an annotation or an attribute on a function, a call
//! that hands a function to the framework, a file whose place is its route.
//!
//! `app.get("/orders", list)` registers a route and `client.get("/orders",
//! options)` sends a request: the names are the same. A call matched by its
//! name alone on one of these lines is the first, and is not reported.

use std::collections::{HashMap, HashSet};

use crate::discovery::Format;
use crate::syntax::{Declared, Facts, Hook};

const VERBS: [&str; 7] = ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"];

/// How a framework spells the verb of a route in a name.
#[derive(Clone, Copy)]
enum Spelled {
    /// `get`
    Lower,
    /// `GET`
    Upper,
    /// `Get`
    Capital,
}

fn is_verb(word: &str, spelled: Spelled) -> bool {
    VERBS.into_iter().any(|verb| match spelled {
        Spelled::Upper => word == verb,
        Spelled::Lower => word.len() == verb.len() && word == verb.to_ascii_lowercase(),
        // A verb is ASCII, so its first byte is a whole character: cutting
        // `word` there could split one of several bytes.
        Spelled::Capital => word
            .strip_prefix(&verb[..1])
            .is_some_and(|rest| rest == verb[1..].to_ascii_lowercase()),
    })
}

/// The words of a name: `axum::routing::get().post` is axum, routing, get,
/// post.
fn segments(name: &str) -> impl Iterator<Item = &str> {
    name.split(['.', ':'])
        .map(|segment| segment.trim_end_matches("()"))
        .filter(|segment| !segment.is_empty())
}

fn last(name: &str) -> &str {
    segments(name).last().unwrap_or(name)
}

/// The first string written without a name among the arguments.
fn positional(hook: &Hook) -> Option<&str> {
    hook.texts
        .iter()
        .find(|(name, _)| name.is_none())
        .map(|(_, text)| text.as_str())
}

/// Whether a string is given to the argument named by one of `keys`.
fn has_key(hook: &Hook, keys: &[&str]) -> bool {
    hook.texts
        .iter()
        .any(|(name, _)| name.as_deref().is_some_and(|name| keys.contains(&name)))
}

/// Whether a function may be among what the call passes.
fn passes_function(hook: &Hook) -> bool {
    !hook.passed.is_empty() || hook.inline > 0
}

/// One file, as the rules read it.
struct File<'a> {
    path: &'a str,
    format: Format,
    source: &'a str,
    facts: &'a Facts,
    /// The lines of the calls that leave the program, which are never the
    /// registration of a route.
    outgoing: &'a [u32],
}

/// The lines where a file registers a route or gives routes a prefix.
/// `outgoing` are the lines of its calls that are certain to leave the
/// program.
pub(crate) fn lines(
    path: &str,
    format: Format,
    source: &str,
    facts: &Facts,
    outgoing: &[u32],
) -> HashSet<u32> {
    let file = File {
        path,
        format,
        source,
        facts,
        outgoing,
    };
    let mut lines = HashSet::new();
    file.declarations(&mut lines);
    file.calls(&mut lines);
    file.mounts(&mut lines);
    file.conventions(&mut lines);
    lines
}

impl File<'_> {
    /// What decorators, annotations and attributes show.
    fn declarations(&self, lines: &mut HashSet<u32>) {
        let mut markers: HashMap<u32, Vec<&Hook>> = HashMap::new();
        for hook in &self.facts.hooks {
            if let Some(marks) = hook.marks {
                markers.entry(marks).or_default().push(hook);
            }
        }
        for declared in &self.facts.symbols {
            let Some(own) = markers.get(&declared.line) else {
                continue;
            };
            let routes = own.iter().filter(|marker| {
                if declared.kind.is_callable() {
                    self.marks_route(declared, marker)
                } else {
                    // A servlet.
                    declared.kind.is_type()
                        && self.format == Format::Java
                        && last(&marker.name) == "WebServlet"
                }
            });
            lines.extend(routes.map(|marker| marker.line));
        }
    }

    /// Whether `marker`, on `function`, makes it answer a route.
    fn marks_route(&self, function: &Declared, marker: &Hook) -> bool {
        let word = last(&marker.name);
        let path = positional(marker);
        let rooted = path.is_some_and(|path| path.starts_with('/'));
        match self.format {
            // Flask, Quart, Bottle: @app.route("/x"); FastAPI, Starlette,
            // Sanic: @router.get("/x")
            Format::Python => match word {
                "route" => path.is_some(),
                _ => {
                    marker.name.contains('.')
                        && rooted
                        && (is_verb(word, Spelled::Lower) || word == "websocket")
                }
            },
            // Spring: @GetMapping("/x"), @RequestMapping("/x"); JAX-RS:
            // @GET; Micronaut: @Get("/x")
            Format::Java => {
                word == "RequestMapping"
                    || word
                        .strip_suffix("Mapping")
                        .is_some_and(|word| is_verb(word, Spelled::Capital))
                    || is_verb(word, Spelled::Upper)
                    || is_verb(word, Spelled::Capital)
            }
            // ASP.NET: [HttpGet("x")], [Route("x")]
            Format::CSharp => {
                word.strip_prefix("Http")
                    .is_some_and(|word| is_verb(word, Spelled::Capital))
                    || (word == "Route" && path.is_some())
                    || (matches!(word, "Function" | "FunctionName")
                        && self.has_http_trigger(marker, function))
            }
            // Actix, Rocket: #[get("/x")], #[route("/x", method = "GET")]
            Format::Rust => rooted && (word == "route" || is_verb(word, Spelled::Lower)),
            // NestJS: @Get(':id')
            Format::JavaScript | Format::TypeScript => {
                word == "All" || is_verb(word, Spelled::Capital)
            }
            _ => false,
        }
    }

    /// Whether a request starts an Azure Function: an attribute of one of
    /// its parameters says so.
    fn has_http_trigger(&self, marker: &Hook, function: &Declared) -> bool {
        let from = marker.line.saturating_sub(1) as usize;
        let to = (function.line.max(marker.line) + 12).min(function.end_line) as usize;
        self.source
            .lines()
            .skip(from)
            .take(to.saturating_sub(from))
            .any(|line| line.contains("HttpTrigger"))
    }

    /// What a call that hands a function to a framework shows.
    fn calls(&self, lines: &mut HashSet<u32>) {
        // A decorator is also a call: it was read as a marker.
        let decorators: HashSet<(u32, &str)> = self
            .facts
            .hooks
            .iter()
            .filter(|hook| hook.marks.is_some())
            .map(|marker| (marker.line, last(&marker.name)))
            .collect();
        let calls = self
            .facts
            .hooks
            .iter()
            .filter(|hook| hook.marks.is_none())
            .filter(|hook| !decorators.contains(&(hook.call, last(&hook.name))))
            .collect::<Vec<_>>();
        for &hook in &calls {
            let word = last(&hook.name);
            let route = match self.format {
                // Fastify, Hapi: server.route({ method, url, handler })
                Format::JavaScript | Format::TypeScript => {
                    (word == "route" && has_key(hook, &["url", "path"]))
                        || self.verb_call(hook, Spelled::Lower)
                }
                Format::Go => self.go_call(hook),
                Format::Python => self.python_call(hook, &calls),
                // ASP.NET minimal API: app.MapGet("/x", handler)
                Format::CSharp => {
                    word.strip_prefix("Map")
                        .is_some_and(|word| is_verb(word, Spelled::Capital))
                        && positional(hook).is_some()
                }
                // Spark, Javalin: get("/x", (request, response) -> ...)
                Format::Java => self.verb_call(hook, Spelled::Lower),
                Format::Rust => {
                    rust_call(hook, &calls, lines);
                    false
                }
                _ => false,
            };
            if route {
                lines.insert(hook.line);
            }
        }
    }

    /// `app.get("/x", handler)`: a route in Express, Koa, Fastify, Javalin,
    /// aiohttp; a request in every HTTP client. It is a route when what is
    /// passed is a function.
    fn verb_call(&self, hook: &Hook, spelled: Spelled) -> bool {
        let word = last(&hook.name);
        (is_verb(word, spelled) || word.eq_ignore_ascii_case("all"))
            && positional(hook).is_some_and(|path| path.starts_with('/') || path == "*")
            && !self.outgoing.contains(&hook.call)
            && passes_function(hook)
    }

    fn go_call(&self, hook: &Hook) -> bool {
        let word = last(&hook.name);
        let path = positional(hook);
        match word {
            // net/http, gorilla/mux: mux.HandleFunc("GET /x", handler)
            "HandleFunc" | "Handle"
                if passes_function(hook)
                    && path.is_some_and(|path| path.starts_with('/') || path.contains(" /")) =>
            {
                true
            }
            // Gin, Echo: r.GET("/x", handler)
            _ if passes_function(hook)
                && path.is_some_and(|path| path.is_empty() || path.starts_with('/'))
                && (is_verb(word, Spelled::Upper) || word == "Any") =>
            {
                true
            }
            // chi, Fiber: r.Get("/x", handler)
            _ => self.verb_call(hook, Spelled::Capital),
        }
    }

    fn python_call(&self, hook: &Hook, calls: &[&Hook]) -> bool {
        let word = last(&hook.name);
        match word {
            // Flask: app.add_url_rule("/x", view_func=view)
            "add_url_rule" | "add_resource" | "add_api_route" => positional(hook).is_some(),
            // Django: path("orders/", views.order_list). One that includes
            // other routes is a prefix, read with them.
            "path" | "re_path" | "url" if hook.name.starts_with("django.") => {
                included(hook, calls).is_none()
            }
            // aiohttp: app.router.add_get("/x", handler)
            _ if word
                .strip_prefix("add_")
                .is_some_and(|word| is_verb(word, Spelled::Lower)) =>
            {
                positional(hook).is_some()
            }
            _ => self.verb_call(hook, Spelled::Lower),
        }
    }

    /// The prefixes the file gives to routes: a router mounted under a
    /// path, a module of routes included under one, a prefix a router gives
    /// itself.
    fn mounts(&self, lines: &mut HashSet<u32>) {
        let calls = self
            .facts
            .hooks
            .iter()
            .filter(|hook| hook.marks.is_none())
            .collect::<Vec<_>>();
        for hook in &calls {
            let word = last(&hook.name);
            let mounted =
                || hook.passed.iter().any(|(key, _)| key.is_none()) || self.names_first(hook);
            let mount = match self.format {
                // Express, Koa: app.use("/api", router); Fastify:
                // app.register(routes, { prefix: "/api" }); koa-router:
                // router = new Router({ prefix: "/api" })
                Format::JavaScript | Format::TypeScript => match word {
                    "use" => {
                        positional(hook).is_some_and(|path| path.starts_with('/')) && mounted()
                    }
                    "register" => has_key(hook, &["prefix"]) && mounted(),
                    "Router" => has_key(hook, &["prefix"]) && self.is_assigned(hook),
                    _ => false,
                },
                Format::Python => match word {
                    // FastAPI: app.include_router(users.router); Flask:
                    // app.register_blueprint(bp)
                    "include_router" | "register_blueprint" => mounted(),
                    "APIRouter" => has_key(hook, &["prefix"]) && self.is_assigned(hook),
                    "Blueprint" => has_key(hook, &["url_prefix"]) && self.is_assigned(hook),
                    // Django: path("api/", include("shop.urls"))
                    "path" | "re_path" | "url" if hook.name.starts_with("django.") => {
                        positional(hook).is_some()
                            && included(hook, &calls).and_then(positional).is_some()
                    }
                    _ => false,
                },
                _ => false,
            };
            if mount {
                lines.insert(hook.line);
            }
        }
    }

    /// Whether the first argument of a call is anything but a string.
    fn names_first(&self, hook: &Hook) -> bool {
        self.source
            .get(hook.span.0..hook.span.1)
            .and_then(|written| {
                written
                    .trim_start_matches('(')
                    .split([',', ')'])
                    .next()
                    .map(str::trim)
            })
            .is_some_and(|first| !first.is_empty() && !first.starts_with(['"', '\'', '`']))
    }

    /// Whether a call is assigned to a variable: `router = APIRouter(…)`.
    fn is_assigned(&self, hook: &Hook) -> bool {
        let Some((before, _)) = (hook.call as usize)
            .checked_sub(1)
            .and_then(|line| self.source.lines().nth(line))
            .and_then(|line| line.split_once('='))
        else {
            return false;
        };
        let name = before
            .split_whitespace()
            .last()
            .unwrap_or_default()
            .trim_end_matches(':');
        !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')
    }

    /// What the place of the file shows: in Next.js the path of a file is
    /// the path of its route.
    fn conventions(&self, lines: &mut HashSet<u32>) {
        if !matches!(self.format, Format::JavaScript | Format::TypeScript) {
            return;
        }
        let (directory, file) = self.path.rsplit_once('/').unwrap_or(("", self.path));
        let stem = file.split('.').next().unwrap_or(file);
        let rooted = format!("/{directory}/");
        let functions = || {
            self.facts
                .symbols
                .iter()
                .filter(|symbol| symbol.kind.is_callable())
        };
        // app/orders/[id]/route.ts exports GET, POST, ...
        if stem == "route" && rooted.contains("/app/") {
            lines.extend(
                functions()
                    .filter(|function| {
                        function.container.is_none() && is_verb(&function.name, Spelled::Upper)
                    })
                    .map(|function| function.line),
            );
        }
        // pages/api/orders.ts exports its handler by default.
        let in_pages = rooted
            .rfind("/pages/")
            .is_some_and(|position| rooted[position + "/pages".len()..].starts_with("/api/"));
        if in_pages {
            let handler = functions().find(|function| function.name == "handler");
            lines.insert(handler.map_or(1, |handler| handler.line));
        }
    }
}

/// The `include` written among the arguments of a Django `path`.
fn included<'h>(hook: &Hook, calls: &[&'h Hook]) -> Option<&'h Hook> {
    calls
        .iter()
        .copied()
        .find(|other| last(&other.name) == "include" && inside(hook, other))
}

/// Whether `inner` is written among the arguments of `outer`.
fn inside(outer: &Hook, inner: &Hook) -> bool {
    outer.span.0 < inner.span.0 && inner.span.1 <= outer.span.1
}

/// axum, Actix: `.route("/x", get(list).post(create))`. The verbs are the
/// calls written inside the arguments, each a route where it is written.
fn rust_call(hook: &Hook, calls: &[&Hook], lines: &mut HashSet<u32>) {
    if last(&hook.name) != "route" || !positional(hook).is_some_and(|path| path.starts_with('/')) {
        return;
    }
    let mut verbs = calls
        .iter()
        .filter(|inner| {
            inside(hook, inner)
                && segments(&inner.name).any(|segment| is_verb(segment, Spelled::Lower))
        })
        .map(|inner| inner.line)
        .peekable();
    if verbs.peek().is_none() {
        lines.insert(hook.line);
    }
    lines.extend(verbs);
}

#[cfg(test)]
mod tests {
    use super::{Spelled, is_verb, lines};
    use crate::discovery::Format;
    use crate::syntax::analyse;

    fn routes(path: &str, format: Format, source: &str, outgoing: &[u32]) -> Vec<u32> {
        let facts = analyse(format, path, source, &[]);
        let mut found = lines(path, format, source, &facts, outgoing)
            .into_iter()
            .collect::<Vec<_>>();
        found.sort_unstable();
        found
    }

    #[test]
    fn a_verb_is_recognised_only_as_its_framework_spells_it() {
        assert!(is_verb("GET", Spelled::Upper));
        assert!(!is_verb("get", Spelled::Upper));
        assert!(is_verb("get", Spelled::Lower));
        assert!(is_verb("Get", Spelled::Capital));
        assert!(!is_verb("GET", Spelled::Capital));
        assert!(!is_verb("getter", Spelled::Lower));
        assert!(!is_verb("Gét", Spelled::Capital));
    }

    #[test]
    fn a_call_that_passes_a_function_is_a_route_and_a_request_is_not() {
        let source = "app.get('/orders', list);\n\
                      app.get('/orders', (req, res) => res.end());\n\
                      client.get('/orders');\n\
                      client.get('https://example.com', done);\n\
                      app.use('/api', router);\n\
                      server.route({ method: 'GET', url: '/x', handler });\n\
                      app.get('/sent', list);\n";
        assert_eq!(
            routes("app.js", Format::JavaScript, source, &[7]),
            [1, 2, 5, 6]
        );
    }

    #[test]
    fn python_routes_are_decorators_registrations_and_prefixes() {
        let source = "from django.urls import include, path\n\
                      router = APIRouter(prefix='/users')\n\
                      @app.route('/a')\n\
                      def a(): pass\n\
                      @router.get('/b')\n\
                      def b(): pass\n\
                      app.add_url_rule('/c', view_func=a)\n\
                      app.router.add_post('/d', b)\n\
                      app.include_router(router)\n\
                      path('e/', a)\n\
                      path('f/', include('shop.urls'))\n\
                      requests.get('/g')\n";
        assert_eq!(
            routes("app.py", Format::Python, source, &[]),
            [2, 3, 5, 7, 8, 9, 10, 11]
        );
    }

    #[test]
    fn annotations_and_attributes_mark_the_routes_of_java_and_csharp() {
        let java = "class Orders {\n\
                    @GetMapping(\"/a\")\n\
                    void a() {}\n\
                    @RequestMapping(\"/b\")\n\
                    void b() {}\n\
                    @Scheduled(cron = \"0 0 * * * *\")\n\
                    void c() {}\n\
                    }\n";
        assert_eq!(routes("Orders.java", Format::Java, java, &[]), [2, 4]);
        let csharp = "class Orders {\n\
                      [HttpGet(\"a\")]\n\
                      public void A() {}\n\
                      [Function(\"b\")]\n\
                      public void B([HttpTrigger(\"get\")] Request request) {}\n\
                      [Function(\"c\")]\n\
                      public void C([TimerTrigger(\"0 0 * * * *\")] Timer timer) {}\n\
                      void Map() { app.MapPost(\"/d\", Create); }\n\
                      }\n";
        assert_eq!(routes("Orders.cs", Format::CSharp, csharp, &[]), [2, 4, 8]);
    }

    #[test]
    fn go_and_rust_routes_are_found_where_the_verb_is_written() {
        let go = "package main\n\
                  func main() {\n\
                  mux.HandleFunc(\"GET /a\", list)\n\
                  r.GET(\"/b\", list)\n\
                  r.Get(\"/c\", list)\n\
                  http.Get(\"https://example.com\")\n\
                  }\n";
        assert_eq!(routes("main.go", Format::Go, go, &[]), [3, 4, 5]);
        let rust = "#[get(\"/a\")]\n\
                    async fn a() {}\n\
                    fn app() -> Router {\n\
                    Router::new()\n\
                    .route(\"/b\", get(a)\n\
                    .post(a))\n\
                    .route(\"/c\", service)\n\
                    }\n";
        assert_eq!(routes("main.rs", Format::Rust, rust, &[]), [1, 5, 6, 7]);
    }

    #[test]
    fn the_place_of_a_file_makes_its_functions_routes() {
        let source = "import x from 'x';\nexport async function GET() {}\nfunction help() {}\n";
        assert_eq!(
            routes("web/app/orders/route.ts", Format::TypeScript, source, &[]),
            [2]
        );
        let source = "import x from 'x';\nexport default function handler(req, res) {}\n";
        assert_eq!(
            routes("pages/api/orders.ts", Format::TypeScript, source, &[]),
            [2]
        );
        assert_eq!(
            routes("lib/orders.ts", Format::TypeScript, source, &[]),
            [0u32; 0]
        );
    }
}

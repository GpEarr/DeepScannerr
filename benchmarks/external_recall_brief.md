# The brief of the annotators

The files of the recall samples (`external_recall.py`) are read by AI agents, not by people. Each agent is given a list
of files and the text below, and nothing else: not the rule catalog, not what DeepScannerr reports, and it is told not to
look for them. It reads every file whole, without running a scanner or searching for patterns, and marks every place
where the code, when it runs, communicates with something outside its own process. The libraries named below are
examples: the agent also marks the ones that are not in the list.

## What counts (category in brackets)

- [http] HTTP/HTTPS/WebSocket requests and clients: fetch, axios, requests, httpx,
  net/http client calls and request construction (http.NewRequest, http.Get,
  client.Do), HttpClient, RestTemplate, WebClient, OkHttp, URL.openConnection,
  Invoke-WebRequest, curl/wget, download of packages, OAuth/OIDC token endpoints,
  browser navigation in e2e tests against a real server (page.goto to a URL).
- [database] connections and queries to a database server: SQL drivers, ORMs
  (an ORM query/save that runs against the DB counts: EF Core SaveChanges,
  LINQ on a DbSet that executes, JPA repository calls, sqlx/diesel queries,
  gorm), Redis, MongoDB, Elasticsearch, Cassandra, etcd, psql/mysql CLI, SQL
  statements in .sql files that reach another server (dblink, foreign servers).
  An embedded in-process DB (SQLite file/memory, H2 mem, HSQL mem) does NOT count.
  A plain SQL DDL/DML file run by the DB itself does NOT count (it is the DB).
- [queue] Kafka, RabbitMQ/AMQP, NATS, SQS/SNS, Pub/Sub, MQTT, Service Bus...
- [rpc] gRPC/Thrift/JSON-RPC/SOAP clients, dial and stub calls; Docker/K8s API
  clients (client-go calls to the API server), RMI, D-Bus, LSP over a socket.
- [socket] outbound TCP/UDP/Unix-socket connections (net.Dial, connect(),
  TcpStream::connect, Socket, DNS lookups, ping). Listening servers do NOT count.
- [file_transfer] ssh/scp/sftp/rsync to a host, git clone/fetch/pull/push/ls-remote,
  docker pull/push, remote mounts, FTP.
- [process] starting another program from code: exec.Command, subprocess,
  Process.Start, ProcessBuilder, Command::new, os.system, child_process,
  Start-Process / & external.exe in PowerShell. In Bash/sh scripts, ordinary
  commands (ls, grep, make, go build, cargo...) do NOT count as external calls;
  in shell only network/remote/DB/package-download/cloud/container commands count
  (curl, wget, git clone/push, ssh, docker pull/run of a remote image, kubectl,
  aws/gcloud/az, psql, apt/pip/npm install that downloads, gh api ...).
- [mail] SMTP sending.
- [cloud] cloud SDK/CLI calls (AWS, GCP, Azure, S3 clients, kubectl, terraform
  providers acting on the cloud).
- [configuration] in configuration files (YAML, JSON, TOML, .properties, .env,
  XML, Dockerfile, compose, CI workflows, Helm values...): a value that tells
  some program WHERE to connect (a URL, host:port, connection string, broker
  list, registry, DB host) – one entry per destination value. Plain links to
  docs/homepages/badges/licenses do NOT count. In CI workflow files, `uses:`
  actions do not count, but steps whose `run:` commands do network work
  (curl, docker push, deploy, gh api, git push) do count under their category.

Loopback/localhost to a real separate server counts (it is still another process).

## What does NOT count

- Calls into project helpers defined in OTHER files (we only count the line
  that itself talks to the outside). A call to a helper defined in THIS file:
  mark the line inside the helper that communicates, not the call site.
- Pure type declarations, interfaces, struct definitions, comments, docs strings,
  log messages that only print a URL, test fixtures that are only string data.
- Constructing a URL string, unless it is a config value (see configuration).
- Mocks, fakes and in-memory doubles that never leave the process (httptest
  server handlers being defined, mock objects). BUT: a real HTTP request sent to
  an httptest.Server counts (sure=false), and a client created against
  WebApplicationFactory/TestServer counts with sure=false.
- Reading/writing local files, environment variables, stdin/stdout, threads,
  in-process channels, signals.
- Listening (bind/listen/serve) without connecting out.

## Granularity

One place = one communicating expression (one call/statement). If a client is
constructed on one line and used on another, mark BOTH: the construction (if it
names a destination or is the client object of a known external library, e.g.
new HttpClient(), redis.NewClient(...), grpc.Dial) and each use (each request).
A chain over several lines is one place: give start..end lines.
In a file with many repetitive calls, still list every one.

A place is `sure` unless the agent is not certain that it leaves the process; only the sure ones enter the rates. Being
exhaustive comes first: a missed place costs more than a doubtful one marked as not sure.

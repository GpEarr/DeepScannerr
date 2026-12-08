//! The HTTP transport: one endpoint, `POST /mcp`, one JSON-RPC message per
//! request, the answer as JSON in the response.
//!
//! This is a deliberately small HTTP/1.1 server on the standard library: it
//! accepts connections and has no code that opens one. Every request must
//! carry the token. A request from a web page is refused by its `Origin`,
//! and one that reaches a loopback address under another name by its `Host`,
//! so a page open in a browser on the same machine cannot use the server.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::{PROTOCOL_VERSIONS, Service, log};

const ENDPOINT: &str = "/mcp";
const DEFAULT_PORT: u16 = 8765;
const MAX_HEAD_BYTES: u64 = 16 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;
const MAX_CONNECTIONS: usize = 32;
const IDLE: Duration = Duration::from_secs(30);
/// How long, and how much, a client may go on sending after its answer.
const LINGER: Duration = Duration::from_secs(2);
const MAX_LINGER_BYTES: u64 = 4 * 1024 * 1024;
/// A token shorter than this is refused: it could be guessed.
const MIN_TOKEN_BYTES: usize = 16;
/// The environment variable that may carry the token.
const TOKEN_VARIABLE: &str = "DEEPSCANNERR_TOKEN";

pub struct Listener {
    listener: TcpListener,
    address: SocketAddr,
    token: String,
}

/// `PORT`, `ADDRESS:PORT` or `localhost:PORT`; an address must be numeric,
/// so that starting the server never asks a name server anything.
fn parse_address(text: &str) -> Result<SocketAddr, String> {
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    if text.is_empty() {
        return Ok(SocketAddr::new(loopback, DEFAULT_PORT));
    }
    if let Ok(port) = text.parse::<u16>() {
        return Ok(SocketAddr::new(loopback, port));
    }
    if let Some(port) = text.strip_prefix("localhost:")
        && let Ok(port) = port.parse::<u16>()
    {
        return Ok(SocketAddr::new(loopback, port));
    }
    text.parse::<SocketAddr>().map_err(|_| {
        format!("{text:?} is not an address to listen on: give PORT or ADDRESS:PORT, with a numeric address")
    })
}

/// The token from the file, else from the environment, else a new one.
fn token(file: Option<&Path>) -> Result<String, String> {
    let checked = |token: &str, origin: &str| {
        let token = token.trim();
        if token.len() < MIN_TOKEN_BYTES || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(format!(
                "the token in {origin} must be at least {MIN_TOKEN_BYTES} printable ASCII \
                 characters with no space"
            ));
        }
        Ok(token.to_string())
    };
    if let Some(file) = file {
        let text = std::fs::read_to_string(file)
            .map_err(|error| format!("cannot read the token in {}: {error}", file.display()))?;
        return checked(&text, &file.display().to_string());
    }
    if let Ok(text) = std::env::var(TOKEN_VARIABLE) {
        return checked(&text, TOKEN_VARIABLE);
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| format!("cannot create a token: {error}; give one with --token-file"))?;
    let token = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    log(&format!("token: {token}"));
    Ok(token)
}

/// Compares in a time that does not depend on where the texts differ.
fn same(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0u8, |difference, (a, b)| difference | (a ^ b))
            == 0
}

/// True when `host`, a `Host` header or the authority of an origin, names
/// this machine by a loopback address.
fn is_loopback_host(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => host.rsplit_once(':').map_or(host, |(name, _)| name),
    };
    name.eq_ignore_ascii_case("localhost")
        || name
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

struct Request {
    method: String,
    path: String,
    /// False for HTTP/1.0 and when the client asks to close.
    keep_alive: bool,
    headers: Vec<(String, String)>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        let mut values = self.headers.iter().filter(|(header, _)| header == name);
        let (_, value) = values.next()?;
        Some(value.as_str())
    }

    fn repeats(&self, name: &str) -> bool {
        self.headers
            .iter()
            .filter(|(header, _)| header == name)
            .count()
            > 1
    }
}

struct Response {
    status: u16,
    body: String,
    /// Extra header lines, each ending with CRLF.
    headers: &'static str,
    close: bool,
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

/// A refusal, as a JSON-RPC error so that every client can show it.
fn refuse(status: u16, message: &str) -> Response {
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": null,
        "error": {"code": -32000, "message": message},
    });
    let headers = match status {
        401 => "WWW-Authenticate: Bearer\r\n",
        405 => "Allow: POST\r\n",
        _ => "",
    };
    Response {
        status,
        body: body.to_string(),
        headers,
        // After a refusal the body may not have been read: start afresh.
        close: true,
    }
}

fn write(stream: &mut TcpStream, response: &Response) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n{}",
        response.status,
        reason(response.status),
        response.body.len(),
        response.headers,
    );
    if !response.body.is_empty() {
        head.push_str("Content-Type: application/json\r\n");
    }
    if response.close {
        head.push_str("Connection: close\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(response.body.as_bytes())?;
    stream.flush()
}

/// Reads the request line and the headers. `Ok(None)` when the client
/// closed the connection between two requests.
fn read_head(reader: &mut BufReader<TcpStream>) -> Result<Option<Request>, Response> {
    let mut limited = reader.take(MAX_HEAD_BYTES);
    let mut lines: Vec<String> = Vec::new();
    loop {
        let mut line = Vec::new();
        match limited.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) if lines.is_empty() => return Ok(None),
            Ok(0) | Err(_) => return Err(refuse(400, "the request is incomplete")),
            Ok(_) => {}
        }
        if !line.ends_with(b"\n") {
            return Err(refuse(431, "the headers of the request are too large"));
        }
        let Ok(line) = String::from_utf8(line) else {
            return Err(refuse(400, "the request is not text"));
        };
        let line = line.trim_end_matches(['\r', '\n']);
        match (line.is_empty(), lines.is_empty()) {
            // An empty line before a request is allowed.
            (true, true) => {}
            (true, false) => break,
            (false, _) => lines.push(line.to_string()),
        }
    }
    let mut first = lines[0].split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (first.next(), first.next(), first.next(), first.next())
    else {
        return Err(refuse(400, "the request line is not valid"));
    };
    if !matches!(version, "HTTP/1.1" | "HTTP/1.0") {
        return Err(refuse(400, "only HTTP/1.1 is spoken here"));
    }
    let mut headers = Vec::new();
    for line in &lines[1..] {
        let Some((name, value)) = line.split_once(':') else {
            return Err(refuse(400, "a header of the request is not valid"));
        };
        if name.is_empty() || name.contains(|character: char| character.is_whitespace()) {
            return Err(refuse(400, "a header of the request is not valid"));
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }
    let mut request = Request {
        method: method.to_string(),
        path: target.split('?').next().unwrap_or_default().to_string(),
        keep_alive: version == "HTTP/1.1",
        headers,
    };
    if let Some(connection) = request.header("connection") {
        let asks = |wanted: &str| {
            connection
                .split(',')
                .any(|option| option.trim().eq_ignore_ascii_case(wanted))
        };
        request.keep_alive = (request.keep_alive && !asks("close")) || asks("keep-alive");
    }
    Ok(Some(request))
}

impl Listener {
    /// Binds the address and settles the token, before anything is scanned.
    pub fn open(address: &str, token_file: Option<&Path>) -> Result<Listener, String> {
        let wanted = parse_address(address)?;
        let token = token(token_file)?;
        let listener = TcpListener::bind(wanted)
            .map_err(|error| format!("cannot listen on {wanted}: {error}"))?;
        let address = listener
            .local_addr()
            .map_err(|error| format!("cannot listen on {wanted}: {error}"))?;
        if !address.ip().is_loopback() {
            log(&format!(
                "warning: listening on {address}, which other machines can reach; the token \
                 and every answer travel unencrypted"
            ));
        }
        log(&format!("listening on http://{address}{ENDPOINT}"));
        Ok(Listener {
            listener,
            address,
            token,
        })
    }

    /// Checks who asks and what, reads the body and answers.
    fn respond(
        &self,
        service: &Service,
        request: &Request,
        reader: &mut BufReader<TcpStream>,
    ) -> Response {
        // A loopback address reached under another name is a page that
        // tricked a browser into resolving its own name to this machine.
        if self.address.ip().is_loopback() && !request.header("host").is_some_and(is_loopback_host)
        {
            return refuse(403, "the Host of the request is not this machine");
        }
        if let Some(origin) = request.header("origin") {
            let authority = origin
                .strip_prefix("http://")
                .or_else(|| origin.strip_prefix("https://"));
            let same_site = request
                .header("host")
                .is_some_and(|host| Some(host) == authority);
            let local = authority.is_some_and(is_loopback_host);
            if !(local || (same_site && !self.address.ip().is_loopback())) {
                return refuse(403, "requests from this origin are not accepted");
            }
        }
        let presented = request
            .header("authorization")
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, token)| token.trim());
        if !presented.is_some_and(|token| same(token.as_bytes(), self.token.as_bytes())) {
            return refuse(
                401,
                "send the token of this server as: Authorization: Bearer <token>",
            );
        }
        if request.path != ENDPOINT {
            return refuse(404, "the only endpoint is /mcp");
        }
        if request.method != "POST" {
            // No stream of server messages is offered: there is none to send.
            return refuse(405, "send each message with POST");
        }
        if request.header("transfer-encoding").is_some() || request.repeats("content-length") {
            return refuse(411, "send the message with a Content-Length");
        }
        let Some(length) = request.header("content-length") else {
            return refuse(411, "send the message with a Content-Length");
        };
        let Ok(length) = length.parse::<usize>() else {
            return refuse(400, "the Content-Length is not a number");
        };
        if length > MAX_BODY_BYTES {
            return refuse(413, "the message is too large");
        }
        let json = request.header("content-type").is_some_and(|kind| {
            let kind = kind.split(';').next().unwrap_or_default().trim();
            kind.eq_ignore_ascii_case("application/json")
        });
        if !json {
            return refuse(415, "send the message as Content-Type: application/json");
        }
        if let Some(version) = request.header("mcp-protocol-version")
            && !PROTOCOL_VERSIONS.contains(&version)
        {
            return refuse(400, "this MCP-Protocol-Version is not supported");
        }
        if request
            .header("expect")
            .is_some_and(|expect| expect.eq_ignore_ascii_case("100-continue"))
            && reader
                .get_mut()
                .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
                .is_err()
        {
            return refuse(400, "the request is incomplete");
        }
        let mut body = vec![0; length];
        if reader.read_exact(&mut body).is_err() {
            return refuse(400, "the request is incomplete");
        }
        let Ok(text) = String::from_utf8(body) else {
            return refuse(400, "the message is not UTF-8 text");
        };
        match service.handle(&text) {
            Some(answer) => Response {
                status: 200,
                body: answer,
                headers: "",
                close: !request.keep_alive,
            },
            // A notification: taken, nothing to say.
            None => Response {
                status: 202,
                body: String::new(),
                headers: "",
                close: !request.keep_alive,
            },
        }
    }

    fn connection(&self, service: &Service, stream: TcpStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(IDLE))?;
        stream.set_write_timeout(Some(IDLE))?;
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(stream);
        loop {
            let response = match read_head(&mut reader) {
                Ok(None) => return Ok(()),
                Ok(Some(request)) => self.respond(service, &request, &mut reader),
                Err(refusal) => refusal,
            };
            write(&mut writer, &response)?;
            if response.close {
                // Closing while the client is still sending would reset the
                // connection and lose the answer: say that nothing more
                // comes, then let the client finish, within bounds.
                writer.shutdown(Shutdown::Write)?;
                reader.get_ref().set_read_timeout(Some(LINGER))?;
                let _ = std::io::copy(&mut reader.take(MAX_LINGER_BYTES), &mut std::io::sink());
                return Ok(());
            }
        }
    }

    /// Serves until the process is stopped.
    pub fn serve(self, service: &Arc<Service>) -> ExitCode {
        let listener = Arc::new(self);
        let open = Arc::new(AtomicUsize::new(0));
        for stream in listener.listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            if open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                open.fetch_sub(1, Ordering::SeqCst);
                let _ = write(&mut stream, &refuse(503, "too many connections, try again"));
                continue;
            }
            let (listener, service, open) = (
                Arc::clone(&listener),
                Arc::clone(service),
                Arc::clone(&open),
            );
            std::thread::spawn(move || {
                let _ = listener.connection(&service, stream);
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_a_port_or_a_numeric_address_with_a_port() {
        let parsed = |text: &str| parse_address(text).map(|address| address.to_string());
        assert_eq!(parsed("").unwrap(), "127.0.0.1:8765");
        assert_eq!(parsed("9000").unwrap(), "127.0.0.1:9000");
        assert_eq!(parsed("localhost:9000").unwrap(), "127.0.0.1:9000");
        assert_eq!(parsed("0.0.0.0:9000").unwrap(), "0.0.0.0:9000");
        assert_eq!(parsed("[::1]:9000").unwrap(), "[::1]:9000");
        assert!(parsed("example.com:9000").is_err());
        assert!(parsed("127.0.0.1").is_err());
    }

    #[test]
    fn only_names_of_this_machine_are_loopback_hosts() {
        for host in [
            "localhost",
            "localhost:8765",
            "127.0.0.1:1",
            "[::1]:8765",
            "LOCALHOST",
        ] {
            assert!(is_loopback_host(host), "{host}");
        }
        for host in [
            "example.com",
            "example.com:8765",
            "127.0.0.1.example.com",
            "10.0.0.1:80",
            "",
        ] {
            assert!(!is_loopback_host(host), "{host}");
        }
    }

    #[test]
    fn tokens_are_compared_whole() {
        assert!(same(b"abcdef", b"abcdef"));
        assert!(!same(b"abcdef", b"abcdeg"));
        assert!(!same(b"abcdef", b"abcde"));
        assert!(!same(b"", b"a"));
    }
}

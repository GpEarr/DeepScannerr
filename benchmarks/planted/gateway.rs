// Planted external calls: Rust.
use std::collections::HashMap;
use std::net::TcpStream;
use std::process::Command;

use lettre::{SmtpTransport, Transport};
use redis::Client as RedisClient;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpStream as AsyncStream;

const API: &str = "https://api.example.com";

pub async fn orders(customer: &str) -> reqwest::Result<String> {
    reqwest::get(format!("{API}/orders/{customer}")).await?.text().await // EXPECT http
}

pub async fn create(body: String) -> reqwest::Result<reqwest::Response> {
    let client = reqwest::Client::new(); // ALLOW @client
    client.post("https://api.example.com/orders").body(body).send().await // EXPECT http @client
}

pub fn blocking() -> reqwest::Result<String> {
    reqwest::blocking::get("https://legacy.example.com/status")?.text() // EXPECT http
}

pub fn rates() -> Result<String, ureq::Error> {
    Ok(ureq::get("https://rates.example.com/latest").call()?.into_string()?) // EXPECT http
}

pub async fn store(url: &str) -> sqlx::Result<sqlx::PgPool> {
    PgPoolOptions::new().max_connections(5).connect(url).await // EXPECT database
}

pub fn local() -> rusqlite::Result<rusqlite::Connection> {
    rusqlite::Connection::open("/var/lib/orders/cache.db")
}

pub fn cache() -> redis::RedisResult<RedisClient> {
    RedisClient::open("redis://cache.example.com:6379") // EXPECT database
}

pub async fn documents() -> mongodb::error::Result<mongodb::Client> {
    mongodb::Client::with_uri_str("mongodb://mongo.example.com:27017").await // EXPECT database
}

pub async fn broker() -> lapin::Result<lapin::Connection> {
    lapin::Connection::connect("amqp://mq.example.com:5672", lapin::ConnectionProperties::default()).await // EXPECT queue
}

pub async fn pricing() -> Result<tonic::transport::Channel, tonic::transport::Error> {
    tonic::transport::Channel::from_static("http://pricing.example.com:50051").connect().await // EXPECT rpc
}

pub fn probe(host: &str) -> std::io::Result<TcpStream> {
    TcpStream::connect((host, 443)) // EXPECT socket
}

pub fn reachable(host: &str) -> bool {
    matches!(TcpStream::connect((host, 5432)), Ok(_)) // EXPECT socket
}

pub async fn probe_async(address: &str) -> std::io::Result<AsyncStream> {
    AsyncStream::connect(address).await // EXPECT socket
}

pub fn archive(directory: &str) -> std::io::Result<std::process::ExitStatus> {
    Command::new("tar").args(["czf", "/tmp/orders.tgz", directory]).status() // EXPECT process
}

pub fn compress(directory: &str) -> std::io::Result<std::process::Child> {
    let mut command = Command::new("gzip"); // EXPECT process
    command.arg("-r").arg(directory);
    command.spawn() // EXPECT process
}

pub fn notify(message: &lettre::Message) -> Result<(), lettre::transport::smtp::Error> {
    let mailer = SmtpTransport::relay("smtp.example.com")?.build(); // EXPECT mail @mail
    mailer.send(message).map(|_| ()) // ALLOW @mail
}

pub async fn invoices() -> aws_sdk_s3::Client {
    let settings = aws_config::load_from_env().await; // ALLOW @s3
    aws_sdk_s3::Client::new(&settings) // EXPECT cloud @s3
}

// Nothing below talks to anything outside the program.
pub fn not_external(settings: &HashMap<String, String>) -> String {
    settings.get("name").map(|name| name.trim().to_string()).unwrap_or_default()
}

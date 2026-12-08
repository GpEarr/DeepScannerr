use actix_web::{get, web, App};
use axum::routing::{get as aget, post};
use axum::Router;
use clap::{Parser, Subcommand};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Scans a directory.
    Scan {
        path: String,
    },
    #[command(name = "check-policy")]
    Check,
    ListAll(ListArgs),
}

#[get("/health")]
async fn health() -> &'static str {
    "ok"
}

async fn list() {}
async fn create() {}
async fn index() {}

fn routes() -> Router {
    Router::new()
        .route("/orders", aget(list).post(create))
        .route("/orders/{id}", post(create))
}

fn actix() {
    App::new().route("/index", web::get().to(index));
}

#[tokio::main]
async fn main() {}

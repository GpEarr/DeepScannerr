use reqwest::Client;
use std::process::Command as Cmd;
use tokio::net::{TcpStream, TcpListener};
use sqlx::*;
mod inner { pub fn f() {} }
const URL: &str = "https://api.example.com";
pub struct S;
enum E { A }
trait T { fn m(&self); }
impl S {
    pub async fn run(&self, id: &str) -> Result<()> {
        let client = Client::new();
        client.get(format!("https://x.example.com/{id}")).send().await?;
        reqwest::get(URL).await?;
        Cmd::new("ls").arg("-l").spawn()?;
        let s = TcpStream::connect("10.0.0.1:80").await?;
        let v = std::env::var("DATABASE_URL")?;
        Ok(())
    }
}
fn main() {}

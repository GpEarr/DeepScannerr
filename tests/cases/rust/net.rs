use tokio::net::{TcpListener, TcpStream};

async fn connect() {
    let stream = TcpStream::connect("localhost:80").await; // call: tokio
}

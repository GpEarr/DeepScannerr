use std::net::TcpStream;

fn ask() {
    let mut stream = TcpStream::connect("localhost:80")?; // call: std::net
    stream.write_all(b"hello")?; // call: std::net
}

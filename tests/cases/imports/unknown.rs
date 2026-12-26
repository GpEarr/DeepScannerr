use some_protocol::BinderClient;

fn ask(url: &str) {
    let one = BinderClient(url); // call: client of another library (by type name)
    let two = FrontClient::new(url); // call: client of another library (by type name)
    let clients = Clients(url);
}

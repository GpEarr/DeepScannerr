use redis::AsyncCommands;
fn f(con: &mut redis::aio::MultiplexedConnection) {
    con.hset("a", "b", 1).await; // !
    con.zrange("a", 0, 1).await; // !
    redis::cmd("PING").query_async(con).await; // !
}
// ---
use aws_sdk_s3::Client;
async fn f(client: &Client) {
    client.put_object().bucket("b").send().await; // !
    client.list_objects_v2().bucket("b").send().await; // !
    client.create_multipart_upload().send().await; // !
    let c = Client::new(&config); // !
}
// ---
use sqlx::PgPool;
async fn f(pool: &PgPool) {
    let p = PgPool::connect(url).await; // !
    sqlx::query("select 1").fetch_all(pool).await; // !
    sqlx::query_as::<_, U>("select 1").fetch_optional(pool).await; // !
    pool.begin().await; // !
}
// ---
use reqwest::Client;
async fn f(c: Client) {
    let r = reqwest::get("https://a").await; // !
    c.post("https://a").json(&b).send().await; // !
    r.bytes_stream(); // !
}
// ---
use mongodb::Collection;
async fn f(c: Collection<Document>) {
    c.insert_many(docs).await; // !
    c.find_one_and_update(a, b).await; // !
    c.aggregate(p).await; // !
    c.create_index(i).await; // !
}
// ---
use lapin::Channel;
async fn f(ch: Channel) {
    ch.basic_qos(1, o).await; // !
    ch.queue_bind("q", "e", "k", o, t).await; // !
    lapin::Connection::connect(a, p).await; // !
}
// ---
use octocrab::Octocrab;
async fn f(o: Octocrab) {
    o.issues("a", "b").create("t").send().await; // !
    o.pulls("a", "b").list().send().await; // !
    o.graphql(&q).await; // !
}
// ---
use kube::Api;
async fn f(pods: Api<Pod>) {
    let c = kube::Client::try_default().await; // !
    pods.patch("n", &pp, &p).await; // !
    pods.log_stream("n", &lp).await; // !
    pods.delete_collection(&dp, &lp).await; // !
}
// ---
use bollard::Docker;
async fn f(d: Docker) {
    let d = Docker::connect_with_local_defaults(); // !
    d.create_container(o, c).await; // !
    d.build_image(o, None, None); // !
    d.start_exec("i", None).await; // !
}
// ---
use etcd_client::Client;
async fn f(mut c: Client) {
    c.lease_grant(5, None).await; // !
    c.member_list().await; // !
    c.txn(t).await; // !
}
// ---
use async_openai::Client;
async fn f(c: Client<OpenAIConfig>) {
    c.chat().create_stream(r).await; // !
    c.embeddings().create(r).await; // !
}
// ---
use rdkafka::producer::FutureProducer;
async fn f(p: FutureProducer, c: StreamConsumer) {
    p.send_result(r); // !
    c.commit_message(&m, mode); // !
    c.fetch_metadata(None, t); // !
}
// ---
use tokio_postgres::Client;
async fn f(c: Client) {
    tokio_postgres::connect(s, NoTls).await; // !
    c.batch_execute("x").await; // !
    c.query_one("x", &[]).await; // !
    c.copy_in("x").await; // !
}
// ---
use elasticsearch::Elasticsearch;
async fn f(c: Elasticsearch) {
    c.search(SearchParts::None).body(b).send().await; // !
    c.indices().create(p).send().await; // !
    c.bulk(p).send().await; // !
}
// ---
use lettre::SmtpTransport;
fn f(m: SmtpTransport) {
    let m = SmtpTransport::relay("smtp.a"); // !
    m.send(&e); // !
    m.test_connection(); // !
}
// ---
use ssh2::Session;
fn f(s: Session) {
    s.userauth_password("u", "p"); // !
    s.scp_send(p, 0, 1, None); // !
    s.channel_session(); // !
    s.sftp(); // !
}
// ---
use git2::Repository;
fn f(r: Repository) {
    Repository::clone("https://a", "b"); // !
    remote.fetch(&["main"], None, None); // !
}
// ---
use serenity::http::Http;
async fn f(h: Http, c: ChannelId) {
    c.send_message(&h, m).await; // !
    h.get_guild(g).await; // !
}

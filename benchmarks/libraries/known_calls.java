import redis.clients.jedis.JedisPool;
import redis.clients.jedis.Jedis;
class A { void f(Jedis j) {
    JedisPool p = new JedisPool("h"); // !
    j.hgetAll("k"); // !
    j.zadd("k", 1, "m"); // !
    j.publish("c", "m"); // !
    p.getResource(); // !
} }
// ---
import software.amazon.awssdk.services.s3.S3Client;
class A { void f(S3Client s3) {
    S3Client c = S3Client.create(); // !
    s3.putObject(r, b); // !
    s3.listObjectsV2Paginator(r); // !
    s3.headBucket(r); // !
} }
// ---
import com.amazonaws.services.sqs.AmazonSQS;
class A { void f(AmazonSQS q) {
    q.sendMessage("u", "b"); // !
    q.receiveMessage(r); // !
    q.changeMessageVisibilityBatch(r); // !
} }
// ---
import okhttp3.OkHttpClient;
class A { void f(OkHttpClient c) {
    c.newCall(r).execute(); // !
    c.newCall(r).enqueue(cb); // !
    c.newWebSocket(r, l); // !
} }
// ---
import org.springframework.web.client.RestTemplate;
class A { void f(RestTemplate t) {
    t.getForObject("u", String.class); // !
    t.exchange("u", HttpMethod.GET, e, String.class); // !
    t.postForEntity("u", b, String.class); // !
    t.headForHeaders("u"); // !
} }
// ---
import org.springframework.data.redis.core.StringRedisTemplate;
class A { void f(StringRedisTemplate t) {
    t.opsForValue().set("k", "v"); // !
    t.hasKey("k"); // !
    t.convertAndSend("c", "m"); // !
    t.expire("k", d); // !
} }
// ---
import com.mongodb.client.MongoCollection;
class A { void f(MongoCollection<Document> c) {
    c.insertOne(d); // !
    c.findOneAndUpdate(a, b); // !
    c.bulkWrite(l); // !
    c.countDocuments(); // !
    c.createIndex(i); // !
} }
// ---
import org.apache.kafka.clients.producer.KafkaProducer;
import org.apache.kafka.clients.consumer.KafkaConsumer;
class A { void f(KafkaProducer<A, B> p, KafkaConsumer<A, B> c) {
    p.send(r); // !
    p.partitionsFor("t"); // !
    c.commitSync(); // !
    c.endOffsets(l); // !
    c.poll(d); // !
} }
// ---
import com.rabbitmq.client.Channel;
class A { void f(Channel c) {
    c.basicPublish("e", "k", null, b); // !
    c.queueDeclare("q", true, false, false, null); // !
    c.basicAck(1, false); // !
    c.exchangeBind("a", "b", "c"); // !
} }
// ---
import io.kubernetes.client.openapi.apis.CoreV1Api;
class A { void f(CoreV1Api a) {
    a.listNamespacedPod("ns").execute(); // !
    a.createNamespacedSecret("ns", s).execute(); // !
} }
// ---
import io.fabric8.kubernetes.client.KubernetesClient;
class A { void f(KubernetesClient c) {
    c.pods().inNamespace("n").list(); // !
    c.apps().deployments().inNamespace("n").withName("a").scale(1); // !
} }
// ---
import org.eclipse.jgit.api.Git;
class A { void f(Git g) {
    Git.cloneRepository().setURI("u").call(); // !
    g.push().call(); // !
    g.fetch().call(); // !
} }
// ---
import org.apache.commons.net.ftp.FTPClient;
class A { void f(FTPClient c) {
    c.connect("h"); // !
    c.login("u", "p"); // !
    c.storeFile("a", in); // !
    c.listFiles("d"); // !
} }
// ---
import com.jcraft.jsch.ChannelSftp;
class A { void f(ChannelSftp s) {
    s.put("a", "b"); // !
    s.ls("a"); // !
    s.mkdir("a"); // !
} }
// ---
import org.elasticsearch.client.RestHighLevelClient;
class A { void f(RestHighLevelClient c) {
    c.index(r, o); // !
    c.search(r, o); // !
    c.indices().create(r, o); // !
    c.bulkAsync(r, o, l); // !
} }
// ---
import com.stripe.model.Charge;
import com.stripe.model.Customer;
class A { void f(Charge c) {
    Charge.create(p); // !
    Customer.list(p); // !
    c.capture(); // !
    Customer.retrieve("i"); // !
} }
// ---
import com.google.cloud.storage.Storage;
class A { void f(Storage s) {
    s.create(i, b); // !
    s.list("b"); // !
    s.signUrl(i, 1, u); // !
    s.downloadTo(i, p); // !
} }
// ---
import com.azure.storage.blob.BlobClient;
class A { void f(BlobClient c) {
    c.uploadFromFile("a"); // !
    c.downloadToFile("a"); // !
    c.deleteIfExists(); // !
    c.exists(); // !
} }
// ---
import org.redisson.api.RedissonClient;
import org.redisson.api.RLock;
class A { void f(RedissonClient r, RLock l) {
    l.tryLock(1, 2, u); // !
    r.getBucket("a").set("b"); // !
    r.getTopic("t").publish("m"); // !
} }
// ---
import com.slack.api.methods.MethodsClient;
class A { void f(MethodsClient m) {
    m.chatPostMessage(r); // !
    m.conversationsHistory(r); // !
} }
// ---
import org.apache.curator.framework.CuratorFramework;
class A { void f(CuratorFramework c) {
    c.start(); // !
    c.create().creatingParentsIfNeeded().forPath("a", b); // !
    c.getData().forPath("a"); // !
} }
// ---
import org.jsoup.Jsoup;
class A { void f() {
    Jsoup.connect("https://a").get(); // !
    Jsoup.connect("https://a").data("a", "b").post(); // !
} }
// ---
import org.eclipse.paho.client.mqttv3.MqttClient;
class A { void f(MqttClient c) {
    c.connect(o); // !
    c.publish("t", m); // !
    c.subscribe("t"); // !
} }
// ---
import org.neo4j.driver.Session;
class A { void f(Session s) {
    s.run("q"); // !
    s.executeWrite(t); // !
    s.beginTransaction(); // !
} }

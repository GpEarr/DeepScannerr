// Planted external calls: Java.
package com.example.orders;

import java.io.IOException;
import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.URI;
import java.net.URL;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.SQLException;
import java.util.List;
import java.util.Map;
import java.util.Properties;

import com.jcraft.jsch.JSch;
import com.jcraft.jsch.Session;
import com.mongodb.client.MongoClient;
import com.mongodb.client.MongoClients;
import com.rabbitmq.client.ConnectionFactory;
import io.grpc.ManagedChannel;
import io.grpc.ManagedChannelBuilder;
import jakarta.mail.Transport;
import jakarta.mail.internet.MimeMessage;
import okhttp3.OkHttpClient;
import okhttp3.Request;
import static java.lang.System.arraycopy;
import org.apache.kafka.clients.producer.KafkaProducer;
import org.apache.kafka.clients.producer.ProducerRecord;
import org.springframework.web.client.RestTemplate;
import redis.clients.jedis.Jedis;
import software.amazon.awssdk.services.s3.S3Client;

public class OrderGateway {
    private static final String API = "https://api.example.com";
    private final HttpClient client = HttpClient.newHttpClient(); // ALLOW @jdk
    private final RestTemplate rest = new RestTemplate(); // ALLOW @rest
    private final OkHttpClient ok = new OkHttpClient(); // ALLOW @ok

    public String orders(String customer) throws IOException, InterruptedException {
        HttpRequest request = HttpRequest.newBuilder(URI.create(API + "/orders/" + customer)).build(); // ALLOW @jdk
        return client.send(request, HttpResponse.BodyHandlers.ofString()).body(); // EXPECT http @jdk
    }

    public String health() {
        return rest.getForObject("https://internal.example.com/health", String.class); // EXPECT http @rest
    }

    public String rates() throws IOException {
        Request request = new Request.Builder().url("https://rates.example.com/latest").build(); // ALLOW @ok
        return ok.newCall(request).execute().body().string(); // EXPECT http @ok
    }

    public int legacy() throws IOException {
        HttpURLConnection connection = (HttpURLConnection) new URL("https://legacy.example.com/status").openConnection(); // EXPECT http
        return connection.getResponseCode(); // ALLOW
    }

    public Connection store(String user, String secret) throws SQLException {
        return DriverManager.getConnection("jdbc:postgresql://pg.example.com:5432/orders", user, secret); // EXPECT database
    }

    // An embedded database runs inside the program: not reported.
    public Connection scratch() throws SQLException {
        return DriverManager.getConnection("jdbc:h2:mem:orders");
    }

    public MongoClient documents() {
        return MongoClients.create("mongodb://mongo.example.com:27017"); // EXPECT database
    }

    public Jedis cache() {
        return new Jedis("cache.example.com", 6379); // EXPECT database
    }

    public void publish(Properties settings, String body) {
        try (KafkaProducer<String, String> producer = new KafkaProducer<>(settings)) { // EXPECT queue @kafka
            producer.send(new ProducerRecord<>("orders", body)); // ALLOW @kafka
        }
    }

    public com.rabbitmq.client.Connection broker() throws Exception {
        ConnectionFactory factory = new ConnectionFactory(); // ALLOW @amqp
        factory.setHost("mq.example.com"); // ALLOW @amqp
        return factory.newConnection(); // EXPECT queue @amqp
    }

    public ManagedChannel pricing() {
        return ManagedChannelBuilder.forAddress("pricing.example.com", 50051).usePlaintext().build(); // EXPECT rpc
    }

    public Socket probe(String host) throws IOException {
        return new Socket(host, 443); // EXPECT socket
    }

    public void ping(Socket socket) throws IOException {
        var writer = new java.io.PrintWriter(socket.getOutputStream()); // EXPECT socket
        writer.println("PING"); // EXPECT socket
        writer.flush(); // EXPECT socket
    }

    public Session remote(String host) throws Exception {
        Session session = new JSch().getSession("deploy", host, 22); // EXPECT file_transfer @ssh
        session.connect(); // ALLOW @ssh
        return session;
    }

    public Process archive(String directory) throws IOException {
        return new ProcessBuilder("tar", "czf", "/tmp/orders.tgz", directory).start(); // EXPECT process
    }

    public Process legacyShell(String command) throws IOException {
        return Runtime.getRuntime().exec(command); // EXPECT process
    }

    public void notifyOps(MimeMessage message) throws Exception {
        Transport.send(message); // EXPECT mail
    }

    public S3Client invoices() {
        return S3Client.create(); // EXPECT cloud
    }

    public void addresses() throws IOException {
        new URL("file:///tmp/a.jar");
        URI.create("/nested/path");
        new InetSocketAddress(0);
        new InetSocketAddress("0.0.0.0", 8080);
        InetAddress.getByName("0.0.0.0");
        InetAddress.getByName("10.0.0.5"); // ALLOW
        new InetSocketAddress("db.internal", 5432); // EXPECT socket
    }

    public void copy(byte[] from, byte[] to) {
        arraycopy(from, 0, to, 0, from.length);
    }

    // Nothing below talks to anything outside the program.
    public URL resource(ClassLoader loader) {
        URL url = loader.getResource("orders.properties");
        return url;
    }

    public Object resourceSource() {
        return Resources.asByteSource(url());
    }

    public List<String> command(ProcessBuilder builder) {
        return builder.command();
    }

    public String notExternal(Map<String, String> settings) {
        String name = settings.get("name");
        return name == null ? "" : name.trim();
    }
}

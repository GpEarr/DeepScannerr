// Planted external calls: Go.
package main

import (
	"context"
	"database/sql"
	"net"
	"net/http"
	"net/smtp"
	"os/exec"
	"strings"

	"github.com/aws/aws-sdk-go-v2/config"
	"github.com/aws/aws-sdk-go-v2/service/s3"
	"github.com/go-resty/resty/v2"
	"github.com/jackc/pgx/v5"
	_ "github.com/lib/pq"
	natsserver "github.com/nats-io/nats-server/v2/server"
	"github.com/nats-io/nats.go"
	"github.com/redis/go-redis/v9"
	"github.com/segmentio/kafka-go"
	"go.mongodb.org/mongo-driver/mongo"
	"go.mongodb.org/mongo-driver/mongo/options"
	"golang.org/x/crypto/ssh"
	"google.golang.org/grpc"
	corev1 "k8s.io/client-go/applyconfigurations/core/v1"
	"k8s.io/client-go/kubernetes/fake"
)

const api = "https://api.example.com"

func orders(customer string) (*http.Response, error) {
	return http.Get(api + "/orders/" + customer) // EXPECT http
}

func create(body string) (*http.Response, error) {
	return http.Post(api+"/orders", "application/json", strings.NewReader(body)) // EXPECT http
}

func withClient(ctx context.Context) (*http.Response, error) {
	request, err := http.NewRequestWithContext(ctx, http.MethodGet, "https://internal.example.com/health", nil) // ALLOW @client
	if err != nil {
		return nil, err
	}
	client := &http.Client{}  // ALLOW @client
	return client.Do(request) // EXPECT http @client
}

func rates() (*resty.Response, error) {
	return resty.New().R().Get("https://rates.example.com/latest") // EXPECT http
}

func store(dsn string) (*sql.DB, error) {
	return sql.Open("postgres", dsn) // EXPECT database
}

func direct(ctx context.Context) (*pgx.Conn, error) {
	return pgx.Connect(ctx, "postgres://orders@pg.example.com:5432/orders") // EXPECT database
}

func documents(ctx context.Context) (*mongo.Client, error) {
	return mongo.Connect(ctx, options.Client().ApplyURI("mongodb://mongo.example.com:27017")) // EXPECT database
}

func cache() *redis.Client {
	return redis.NewClient(&redis.Options{Addr: "cache.example.com:6379"}) // EXPECT database
}

func publish(ctx context.Context, body []byte) error {
	writer := &kafka.Writer{Addr: kafka.TCP("kafka.example.com:9092"), Topic: "orders"} // EXPECT queue @kafka
	return writer.WriteMessages(ctx, kafka.Message{Value: body})                        // ALLOW @kafka
}

func bus() (*nats.Conn, error) {
	return nats.Connect("nats://bus.example.com:4222") // EXPECT queue
}

func pricing() (*grpc.ClientConn, error) {
	return grpc.Dial("pricing.example.com:50051", grpc.WithInsecure()) // EXPECT rpc
}

func probe(host string) (net.Conn, error) {
	return net.Dial("tcp", host+":443") // EXPECT socket
}

func remote(host string, settings *ssh.ClientConfig) (*ssh.Client, error) {
	return ssh.Dial("tcp", host+":22", settings) // EXPECT file_transfer
}

func archive(directory string) error {
	return exec.Command("tar", "czf", "/tmp/orders.tgz", directory).Run() // EXPECT process
}

func compress(directory string) ([]byte, error) {
	command := exec.Command("gzip", "-r", directory) // EXPECT process
	command.Dir = directory
	return command.Output() // EXPECT process
}

func notify(message []byte) error {
	return smtp.SendMail("smtp.example.com:587", nil, "orders@example.com", []string{"ops@example.com"}, message) // EXPECT mail
}

func invoices(ctx context.Context) (*s3.Client, error) {
	settings, err := config.LoadDefaultConfig(ctx) // ALLOW @s3
	if err != nil {
		return nil, err
	}
	return s3.NewFromConfig(settings), nil // EXPECT cloud @s3
}

// Nothing below talks to anything outside the program.
type registry struct{ values map[string]string }

func (r *registry) Get(key string) string { return r.values[key] }

func notExternal(r *registry) string {
	return strings.ToUpper(r.Get("name"))
}

func testClient() *fake.Clientset {
	return fake.NewSimpleClientset()
}

func podBody() *corev1.PodApplyConfiguration {
	return corev1.Pod("orders", "default")
}

func gitPath() (string, error) {
	return exec.LookPath("git")
}

func localDB() (*sql.DB, error) {
	return sql.Open("sqlite3", "orders.db")
}

func embedded(server *natsserver.Server) (*nats.Conn, error) {
	return nats.Connect("", nats.InProcessServer(server))
}

type ordersClient struct {
	http *http.Client
}

func newOrdersClient() *ordersClient {
	return &ordersClient{
		http: http.DefaultClient, // EXPECT http
	}
}

func sendGreeting(conn net.Conn) error {
	_, err := conn.Write([]byte("HELO orders\r\n")) // EXPECT socket
	return err
}

import "github.com/redis/go-redis/v9"
func f(ctx context.Context, rdb *redis.Client) {
	val := rdb.HGetAll(ctx, "k") // !
	rdb.ZAdd(ctx, "z", redis.Z{Score: 1}) // !
	pipe := rdb.TxPipeline() // !
	pipe.Exec(ctx) // !
	rdb.XReadGroup(ctx, &redis.XReadGroupArgs{}) // !
}
// ---
import "github.com/aws/aws-sdk-go-v2/service/dynamodb"
func f(ctx context.Context, cfg aws.Config) {
	c := dynamodb.NewFromConfig(cfg) // !
	c.BatchWriteItem(ctx, in) // !
	c.TransactWriteItems(ctx, in) // !
	c.DescribeTable(ctx, in) // !
}
// ---
import "github.com/aws/aws-sdk-go/service/ec2"
func f(svc *ec2.EC2) {
	svc.DescribeInstancesWithContext(ctx, in) // !
	svc.RunInstances(in) // !
	svc.DescribeVolumesPages(in, g) // !
}
// ---
import "github.com/slack-go/slack"
func f() {
	api := slack.New(token) // !
	api.PostMessage(channel, slack.MsgOptionText("a", false)) // !
	api.GetConversationHistory(p) // !
	rtm := api.NewRTM() // !
	api.UploadFileV2(p) // !
}
// ---
import "github.com/google/go-github/v60/github"
func f(ctx context.Context, client *github.Client) {
	client.Repositories.ListByOrg(ctx, "o", nil) // !
	client.PullRequests.Create(ctx, "o", "r", pr) // !
	client.Issues.CreateComment(ctx, "o", "r", 1, c) // !
	client.Git.GetRef(ctx, "o", "r", "ref") // !
}
// ---
import clientset "k8s.io/client-go/kubernetes"
func f(ctx context.Context, cs *clientset.Clientset) {
	cs.CoreV1().Pods("ns").List(ctx, metav1.ListOptions{}) // !
	cs.AppsV1().Deployments("ns").Patch(ctx, "n", t, d, o) // !
	cs.Discovery().ServerVersion() // !
}
// ---
import "go.mongodb.org/mongo-driver/mongo"
func f(ctx context.Context, coll *mongo.Collection) {
	coll.InsertMany(ctx, docs) // !
	coll.Aggregate(ctx, p) // !
	coll.Indexes().CreateOne(ctx, m) // !
	coll.BulkWrite(ctx, m) // !
	coll.Watch(ctx, p) // !
}
// ---
import "gorm.io/gorm"
func f(db *gorm.DB) {
	db.Where("a = ?", 1).First(&u) // !
	db.CreateInBatches(us, 10) // !
	db.Model(&u).Updates(m) // !
	db.AutoMigrate(&u) // !
}
// ---
import "github.com/jackc/pgx/v5/pgxpool"
func f(ctx context.Context) {
	pool, err := pgxpool.New(ctx, url) // !
	pool.QueryRow(ctx, "select 1").Scan(&n) // !
	pool.SendBatch(ctx, b) // !
	pool.CopyFrom(ctx, t, c, r) // !
}
// ---
import "github.com/IBM/sarama"
func f(c sarama.Client, p sarama.SyncProducer) {
	p.SendMessage(m) // !
	sarama.NewConsumerGroup(b, "g", cfg) // !
	a, _ := sarama.NewClusterAdmin(b, cfg) // !
	a.CreateTopic("t", d, false) // !
	c.RefreshMetadata("t") // !
}
// ---
import "github.com/hashicorp/consul/api"
func f(c *api.Client) {
	c.KV().Get("k", nil) // !
	c.Agent().ServiceRegister(r) // !
	c.Health().Service("s", "", true, nil) // !
	c.Session().RenewPeriodic("t", "i", nil, ch) // !
}
// ---
import "github.com/hashicorp/vault/api"
func f(c *api.Client) {
	c.Logical().Read("secret/x") // !
	c.Sys().Unseal("k") // !
	c.Auth().Token().LookupSelf() // !
}
// ---
import "github.com/pkg/sftp"
func f(c *sftp.Client) {
	c.Open("a") // !
	c.MkdirAll("a") // !
	c.ReadDir("a") // !
	c.PosixRename("a", "b") // !
}
// ---
import "github.com/minio/minio-go/v7"
func f(ctx context.Context, m *minio.Client) {
	m.FPutObject(ctx, "b", "o", "f", minio.PutObjectOptions{}) // !
	m.PresignedGetObject(ctx, "b", "o", d, v) // !
	m.MakeBucket(ctx, "b", minio.MakeBucketOptions{}) // !
	m.StatObject(ctx, "b", "o", minio.StatObjectOptions{}) // !
}
// ---
import "github.com/bwmarrin/discordgo"
func f() {
	s, _ := discordgo.New("Bot x") // !
	s.ChannelMessageSend("c", "m") // !
	s.GuildMemberRoleAdd("g", "u", "r") // !
	s.InteractionRespond(i, r) // !
}
// ---
import "go.etcd.io/etcd/client/v3"
func f(ctx context.Context, c *clientv3.Client) {
	c.Grant(ctx, 5) // !
	c.KeepAlive(ctx, id) // !
	c.MemberList(ctx) // !
}
// ---
import "github.com/stripe/stripe-go/v80/paymentintent"
func f() {
	paymentintent.New(p) // !
	paymentintent.Capture("id", p) // !
}
// ---
import "github.com/sashabaranov/go-openai"
func f(ctx context.Context, c *openai.Client) {
	c.CreateChatCompletionStream(ctx, r) // !
	c.CreateEmbeddings(ctx, r) // !
	c.CreateTranscription(ctx, r) // !
}
// ---
import "cloud.google.com/go/storage"
func f(ctx context.Context, c *storage.Client) {
	c.Bucket("b").Object("o").NewReader(ctx) // !
	c.Bucket("b").Objects(ctx, nil) // !
	c.Bucket("b").Object("o").Attrs(ctx) // !
}
// ---
import "github.com/go-git/go-git/v5"
func f(r *git.Repository, w *git.Worktree) {
	git.PlainClone("d", false, o) // !
	r.Push(o) // !
	r.FetchContext(ctx, o) // !
	w.Pull(o) // !
}
// ---
import "github.com/eclipse/paho.mqtt.golang"
func f(c mqtt.Client) {
	c.Connect() // !
	c.SubscribeMultiple(t, h) // !
	c.Publish("t", 0, false, "m") // !
}
// ---
import "github.com/go-ldap/ldap/v3"
func f(l *ldap.Conn) {
	l.Bind("u", "p") // !
	l.SearchWithPaging(r, 10) // !
	l.ModifyDN(r) // !
	l.PasswordModify(r) // !
}
// ---
import "github.com/miekg/dns"
func f(m *dns.Msg) {
	dns.Exchange(m, "8.8.8.8:53") // !
	new(dns.Transfer).In(m, "a:53") // !
}
// ---
import "github.com/chromedp/chromedp"
func f(ctx context.Context) {
	chromedp.Run(ctx, chromedp.Navigate("https://a")) // !
	chromedp.NewRemoteAllocator(ctx, "ws://a") // !
}
// ---
import "github.com/digitalocean/godo"
func f(ctx context.Context, c *godo.Client) {
	c.Droplets.Create(ctx, r) // !
	c.Kubernetes.GetKubeConfig(ctx, "i") // !
}

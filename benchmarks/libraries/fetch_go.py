"""fetch_go.py <dir> <map.json>: downloads the Go module of each module of the Go rules, at its latest major version.

<map.json> gets, for each module of the rules, the module path and version read, or null."""
import functools,json,os,re,socket,sys,tomllib,urllib.request,urllib.error,concurrent.futures as cf
ROOT=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); out,mapping=sys.argv[1:3]
RULES=tomllib.load(open(ROOT+"/crates/core/rules/go.toml","rb"))["rule"]; P="https://proxy.golang.org/"
socket.getaddrinfo=functools.lru_cache(None)(socket.getaddrinfo)      # one lookup, not one for each request
low=lambda s:re.sub("[A-Z]",lambda m:"!"+m[0].lower(),s)
def get(u,n=4):
    for i in range(n):
        try: return urllib.request.urlopen(urllib.request.Request(P+u,headers={"Disable-Module-Fetch":"true"}),timeout=8 if u.endswith('@latest') else 90).read()      # what the proxy has already
        except urllib.error.HTTPError as e:
            if e.code in(400,403,404,410): return None
        except Exception: pass
    return None
@functools.lru_cache(None)
def latest(m):
    r=get(low(m)+"/@latest"); return json.loads(r)["Version"] if r else None
# Modules with a very high major version, which probing one by one would take long to reach.
START={"github.com/google/go-github":60,"github.com/stripe/stripe-go":72,"github.com/tencentcloud/tencentcloud-sdk-go":2}
# The services of the large SDKs are modules of their own.
AWS="accessanalyzer acm apigateway apigatewayv2 appconfig applicationautoscaling appsync athena autoscaling backup batch bedrock bedrockagentruntime bedrockruntime cloudcontrol cloudformation cloudfront cloudtrail cloudwatch cloudwatchevents cloudwatchlogs codeartifact codebuild codecommit codedeploy codepipeline cognitoidentity cognitoidentityprovider comprehend configservice costexplorer databasemigrationservice dax docdb dynamodb dynamodbstreams ebs ec2 ec2instanceconnect ecr ecrpublic ecs efs eks elasticache elasticbeanstalk elasticloadbalancing elasticloadbalancingv2 elasticsearchservice emr eventbridge firehose fsx glacier glue guardduty iam identitystore inspector2 iot iotdataplane kafka kinesis kinesisvideo kms lakeformation lambda lightsail macie2 marketplacemetering mediaconvert memorydb mq neptune networkfirewall opensearch organizations pinpoint polly pricing ram rds rdsdata redshift redshiftdata rekognition resourcegroupstaggingapi route53 route53domains route53resolver s3 s3control sagemaker sagemakerruntime scheduler schemas secretsmanager securityhub servicecatalog servicediscovery servicequotas ses sesv2 sfn shield sns sqs ssm sso ssoadmin ssooidc sts support synthetics textract timestreamquery timestreamwrite transcribe transfer translate waf wafv2 workspaces xray".split()
FAMILY={"github.com/aws/aws-sdk-go*":["github.com/aws/aws-sdk-go","github.com/aws/aws-sdk-go-v2","github.com/aws/aws-sdk-go-v2/config","github.com/aws/aws-sdk-go-v2/credentials","github.com/aws/aws-sdk-go-v2/feature/s3/manager","github.com/aws/aws-sdk-go-v2/feature/ec2/imds","github.com/aws/aws-sdk-go-v2/feature/dynamodb/attributevalue",*["github.com/aws/aws-sdk-go-v2/service/"+s for s in AWS]],
"cloud.google.com/go*":["cloud.google.com/go"+s for s in ["","/storage","/bigquery","/bigtable","/spanner","/firestore","/datastore","/pubsub","/logging","/monitoring","/trace","/compute","/compute/metadata","/container","/kms","/secretmanager","/iam","/run","/functions","/cloudtasks","/scheduler","/speech","/texttospeech","/translate","/vision","/language","/videointelligence","/vertexai","/aiplatform","/auth","/errorreporting","/profiler","/redis","/memcache","/artifactregistry","/cloudbuild","/dns","/resourcemanager","/serviceusage","/dataflow","/dataproc","/dialogflow","/documentai","/cloudsqlconn","/alloydbconn"]],
"github.com/Azure/azure-sdk-for-go*":["github.com/Azure/azure-sdk-for-go","github.com/Azure/azure-sdk-for-go/sdk/azcore","github.com/Azure/azure-sdk-for-go/sdk/azidentity",*["github.com/Azure/azure-sdk-for-go/sdk/"+s for s in "storage/azblob storage/azqueue storage/azfile storage/azdatalake data/azcosmos data/aztables messaging/azservicebus messaging/azeventhubs messaging/eventgrid/azeventgrid security/keyvault/azsecrets security/keyvault/azkeys security/keyvault/azcertificates containers/azcontainerregistry ai/azopenai monitor/query/azlogs monitor/query/azmetrics resourcemanager/compute/armcompute resourcemanager/network/armnetwork resourcemanager/resources/armresources resourcemanager/storage/armstorage resourcemanager/containerservice/armcontainerservice resourcemanager/dns/armdns resourcemanager/privatedns/armprivatedns resourcemanager/keyvault/armkeyvault resourcemanager/authorization/armauthorization resourcemanager/msi/armmsi resourcemanager/monitor/armmonitor resourcemanager/subscription/armsubscription resourcemanager/containerregistry/armcontainerregistry resourcemanager/sql/armsql resourcemanager/cosmos/armcosmos resourcemanager/appservice/armappservice".split()]],
"github.com/Azure/go-autorest*":["github.com/Azure/go-autorest/autorest","github.com/Azure/go-autorest/autorest/adal","github.com/Azure/go-autorest/autorest/azure/auth","github.com/Azure/go-autorest/autorest/azure/cli"],
"github.com/alibabacloud-go/*":["github.com/alibabacloud-go/"+s for s in "darabonba-openapi ecs-20140526 alidns-20150109 dysmsapi-20170525 cs-20151215 slb-20140515 vpc-20160428 cdn-20180510 cas-20200407 sts-20150401 openapi-util tea".split()],
"github.com/aliyun/*":["github.com/aliyun/"+s for s in "alibaba-cloud-sdk-go aliyun-oss-go-sdk alibabacloud-oss-go-sdk-v2 aliyun-log-go-sdk credentials-go aliyun-tablestore-go-sdk aliyun-datahub-sdk-go fc-go-sdk aliyun-mns-go-sdk".split()],
"github.com/tencentcloud/tencentcloud-sdk-go*":["github.com/tencentcloud/tencentcloud-sdk-go/tencentcloud/"+s for s in "common cvm dnspod sms cdn clb vpc tke ssl sts cos teo monitor cls hunyuan tcr".split()],
"github.com/volcengine/*":["github.com/volcengine/"+s for s in "volcengine-go-sdk volc-sdk-golang ve-tos-golang-sdk vikingdb-go-sdk".split()],
"github.com/libdns/*":["github.com/libdns/"+s for s in "libdns cloudflare route53 googleclouddns digitalocean gandi hetzner azure alidns tencentcloud dnspod duckdns godaddy namecheap ovh porkbun vultr rfc2136 acmedns desec linode netcup powerdns".split()],
"github.com/kvtools/*":["github.com/kvtools/"+s for s in "valkeyrie boltdb consul dynamodb etcdv3 redis zookeeper".split()],
"go.opentelemetry.io/otel/exporters/otlp*":["go.opentelemetry.io/otel/exporters/otlp/"+s for s in "otlptrace otlptrace/otlptracegrpc otlptrace/otlptracehttp otlpmetric/otlpmetricgrpc otlpmetric/otlpmetrichttp otlplog/otlploggrpc otlplog/otlploghttp".split()],
"go.opentelemetry.io/contrib/detectors*":["go.opentelemetry.io/contrib/detectors/"+s for s in "gcp aws/ec2 aws/ecs aws/eks aws/lambda azure/azurevm".split()],
"go.opentelemetry.io/contrib/exporters*":["go.opentelemetry.io/contrib/exporters/autoexport"],
"github.com/foxxorcat/*":["github.com/foxxorcat/mopan-sdk-go","github.com/foxxorcat/weiyun-sdk-go"],"github.com/xhofe/*":["github.com/xhofe/tache","github.com/xhofe/wopan-sdk-go","github.com/xhofe/115-sdk-go"],
"github.com/henrybear327/*":["github.com/henrybear327/Proton-API-Bridge","github.com/henrybear327/go-proton-api"],"github.com/waffo-com/*":["github.com/waffo-com/waffo-go","github.com/waffo-com/waffo-pancake-sdk-go"],
"github.com/cloudwego/eino-ext*":["github.com/cloudwego/eino-ext/components/"+s for s in "model/openai model/ollama model/claude model/gemini model/deepseek model/qwen model/ark embedding/openai embedding/ark tool/mcp tool/duckduckgo tool/googlesearch retriever/redis retriever/milvus indexer/milvus".split()],
"github.com/minio/minio-go*":["github.com/minio/minio-go"],"github.com/scaleway/scaleway-sdk-go*":["github.com/scaleway/scaleway-sdk-go"],
"github.com/stackitcloud/stackit-sdk-go*":["github.com/stackitcloud/stackit-sdk-go/core","github.com/stackitcloud/stackit-sdk-go/services/dns","github.com/stackitcloud/stackit-sdk-go/services/iaas","github.com/stackitcloud/stackit-sdk-go/services/ske","github.com/stackitcloud/stackit-sdk-go/services/objectstorage"],
"github.com/ionos-cloud/sdk-go*":["github.com/ionos-cloud/sdk-go"],"github.com/lestrrat-go/jwx*/jwk*":["github.com/lestrrat-go/jwx"],"github.com/oracle/oci-go-sdk*":["github.com/oracle/oci-go-sdk"],
**{m:[x] for m,x in(("github.com/elastic/elastic-transport-go*","github.com/elastic/elastic-transport-go/v8"),("github.com/qiniu/go-sdk*","github.com/qiniu/go-sdk/v7"),("gitlab.com/gitlab-org/api*","gitlab.com/gitlab-org/api/client-go"),("gotest.tools/icmd*","gotest.tools"),("tailscale.com/client*","tailscale.com"),("tailscale.com/control/controlhttp*","tailscale.com"),("tailscale.com/tsnet*","tailscale.com"),("go.pinniped.dev/pkg/oidcclient*","go.pinniped.dev"))},
"github.com/gomodule/redigo/redis":["github.com/gomodule/redigo"],"github.com/github/copilot-sdk*":["github.com/github/copilot-sdk/go"],"github.com/microsoft/azure-devops-go-api*":["github.com/microsoft/azure-devops-go-api/azuredevops"],"github.com/GoogleCloudPlatform/opentelemetry-operations-go*":["github.com/GoogleCloudPlatform/opentelemetry-operations-go/exporter/trace","github.com/GoogleCloudPlatform/opentelemetry-operations-go/exporter/metric"],"github.com/LuxorLabs/tenki-sdk-go*":["github.com/LuxorLabs/tenki-sdk-go/sandbox","github.com/LuxorLabs/tenki-sdk-go/tenki"],"github.com/tencentcloud/CubeSandbox*":["github.com/tencentcloud/CubeSandbox/sdk/go"],"gocloud.dev/*":["gocloud.dev"],"google.golang.org/api*":["google.golang.org/api"],"google.golang.org/appengine/urlfetch*":["google.golang.org/appengine"]}
@functools.lru_cache(None)
def major(m):
    """The module, at its highest major version."""
    best=(m,latest(m))
    if m.startswith("gopkg.in/"): return best if best[1] else None
    base=re.sub(r"/v\d+$","",m); n=max(START.get(base,2),int(re.search(r"/v(\d+)$",m)[1])+1 if base!=m else 2); gap=0
    while gap<(4 if n<20 else 12) and n<200:
        v=latest(f"{base}/v{n}")
        if v: best=(f"{base}/v{n}",v); gap=0
        else: gap+=1
        n+=1
    return best if best[1] else None
def find(m):
    if m in FAMILY: return m,[r for r in map(major,FAMILY[m]) if r]
    s=m.rstrip("*").rstrip("/")
    if "." not in s.split("/")[0]: return m,"standard library"
    while s.count("/")>=1 and not (s.startswith("github.com/") and s.count("/")<2):
        r=major(s)
        if r: return m,[r]
        s=s.rsplit("/",1)[0]
    return m,None
def load(x):
    m,v=x; f=f"{out}/{m.replace('/','~')}@{v}.zip"
    if not os.path.exists(f):
        b=get(f"{low(m)}/@v/{low(v)}.zip")
        if not b: return x,"no archive"
        open(f+".part","wb").write(b); os.replace(f+".part",f)
    return x,os.path.getsize(f)
mods=sorted({m for r in RULES for m in r.get("modules",[])})
with cf.ThreadPoolExecutor(24) as ex:
    M=json.load(open(mapping)) if os.path.exists(mapping) else {}
    for i,(m,v) in enumerate(ex.map(find,[m for m in mods if m not in M])):
        M[m]=v
        if i%50==0: print(i,m,flush=True)
    json.dump(M,open(mapping,"w"),indent=0)
    todo=sorted({tuple(x) for v in M.values() if isinstance(v,list) for x in v}); print(len(mods),"modules of the rules;",len(todo),"to download; not found:",[m for m,v in M.items() if not v]); size=0
    for x,s in ex.map(load,todo):
        if isinstance(s,str): print(x,s)
        else: size+=s
print(size>>20,"MB")

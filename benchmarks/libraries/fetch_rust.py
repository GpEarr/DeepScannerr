"""fetch_rust.py <dir> <map.json>: downloads the crate of each module of the Rust rules, at its latest stable version."""
import json,os,re,sys,tomllib,urllib.request,urllib.error,concurrent.futures as cf
ROOT=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); out,mapping=sys.argv[1:3]
RULES=tomllib.load(open(ROOT+"/crates/core/rules/rust.toml","rb"))["rule"]
def get(u):
    for i in range(3):
        try: return urllib.request.urlopen(urllib.request.Request(u,headers={"User-Agent":"library-register"}),timeout=60).read()
        except urllib.error.HTTPError as e:
            if e.code in(403,404,410): return None
        except Exception: pass
def where(n): n=n.lower(); return f"{len(n)}/{n}" if len(n)<3 else f"3/{n[0]}/{n}" if len(n)==3 else f"{n[:2]}/{n[2:4]}/{n}"
def newest(n):
    b=get("https://index.crates.io/"+where(n))
    if not b: return None
    L=[json.loads(l) for l in b.splitlines()]; key=lambda v:[int(x) for x in v["vers"].split("+")[0].split("-")[0].split(".")]
    S=[v for v in L if not v["yanked"] and "-" not in v["vers"]] or [v for v in L if not v["yanked"]]
    if not S: return None
    v=max(S,key=key); return v["name"],v["vers"]
AWS="s3 dynamodb sqs sns ec2 sts ssm secretsmanager kms lambda iam cloudwatch cloudwatchlogs ecr ecs eks kinesis firehose route53 sesv2 sfn eventbridge bedrockruntime bedrock cloudformation cloudfront athena glue rds redshiftdata apigateway autoscaling cognitoidentityprovider sso ssooidc organizations dynamodbstreams s3control ebs elasticloadbalancingv2 pricing sagemakerruntime transcribe textract polly".split()
GOOGLE="google-drive3 google-sheets4 google-storage1 google-gmail1 google-calendar3 google-youtube3 google-pubsub1 google-bigquery2 google-cloudkms1 google-secretmanager1 google-apis-common google-cloud-storage google-cloud-pubsub google-cloud-bigquery google-cloud-spanner google-cloud-auth google-cloud-gax google-cloud-kms-v1 google-cloud-secretmanager-v1 google-cloud-aiplatform-v1 google-cloud-token google-cloud-default google-cloud-metadata".split()
FAMILY={"aws_sdk_*":["aws-sdk-"+s for s in AWS],"aws_smithy_*":["aws-smithy-runtime","aws-smithy-http-client","aws-smithy-async","aws-smithy-runtime-api"],"azure_*":["azure_core","azure_identity","azure_storage_blob","azure_storage","azure_storage_blobs","azure_storage_queues","azure_storage_datalake","azure_data_cosmos","azure_data_tables","azure_security_keyvault_secrets","azure_security_keyvault_keys","azure_security_keyvault","azure_messaging_eventhubs","azure_messaging_servicebus","azure_svc_blobstorage"],
"google_*":GOOGLE[:11],"google_cloud_*":GOOGLE[11:],"rusoto_*":["rusoto_core","rusoto_credential","rusoto_s3","rusoto_dynamodb","rusoto_sqs","rusoto_sns","rusoto_ec2","rusoto_sts","rusoto_kinesis","rusoto_lambda","rusoto_kms","rusoto_ssm","rusoto_logs","rusoto_cloudwatch","rusoto_secretsmanager","rusoto_ecr"]}
# Crates whose library has another name than the package.
NAMED={"sd_notify":"sd-notify","zmq":"zmq","open":"open","dbus":"dbus","websocket_lite":"websocket-lite","async_openai_wasm":"async-openai-wasm","paho_mqtt":"paho-mqtt","stripe":"async-stripe","nats":"nats","hf_hub":"hf-hub","systemd":"systemd","rig":"rig-core","domain":"domain","capnp_rpc":"capnp-rpc","tonic_health":"tonic-health","trust_dns_client":"trust-dns-client","nix":"nix","async_std":"async-std","eframe":"eframe","gloo":"gloo","snapbox":"snapbox","thrift":"thrift","alloy":"alloy","ethers":"ethers"}
ALSO={"alloy":["alloy-provider","alloy-contract","alloy-rpc-client","alloy-transport"],"ethers":["ethers-providers"],"jsonrpsee":["jsonrpsee-http-client","jsonrpsee-ws-client","jsonrpsee-core"],"stripe":["async-stripe"],"sentry":["sentry-core"],"sqlx":["sqlx-core","sqlx-postgres","sqlx-mysql"],"gix":["gix-protocol","gix-transport"],"kube":["kube-client","kube-runtime"],"opendal":["opendal-core"],"wasmtime_wasi_http":[],"sentry":["sentry"],"bollard":[],"teloxide":["teloxide-core"],"rmcp":[],"serenity":[],"tonic":["tonic-prost"],"hickory_resolver":["hickory-net"],"rig":["rig-core"],"openssh":["openssh-sftp-client"],"eframe":["ehttp"],"mongodb":[],"gloo":["gloo-net"],"reqwasm":["gloo-net"],"aerospike":["aerospike-core"],"posthog_rs":["posthog"],"jsonrpc_core_client":["jsonrpc-client-transports"],"tarpc":[],"twilight_http":[]}
def find(m):
    if m in FAMILY: return m,[r for r in map(newest,FAMILY[m]) if r]
    c=m.split("::")[0]
    if c in("std","core"): return m,"standard library"
    r=newest(NAMED.get(c,c)) or newest(c.replace("_","-"))
    return m,([r]+[x for x in map(newest,ALSO.get(c,[])) if x]) if r else None
def load(x):
    n,v=x; f=f"{out}/{n}@{v}.crate"
    if not os.path.exists(f):
        b=get(f"https://static.crates.io/crates/{n}/{n}-{v}.crate")
        if not b: return x,"no archive"
        open(f+".part","wb").write(b); os.replace(f+".part",f)
    return x,os.path.getsize(f)
mods=sorted({m for r in RULES for m in r.get("modules",[])})
with cf.ThreadPoolExecutor(24) as ex:
    M=json.load(open(mapping)) if os.path.exists(mapping) else dict(ex.map(find,mods)); json.dump(M,open(mapping,"w"),indent=0)
    todo=sorted({tuple(x) for v in M.values() if isinstance(v,list) for x in v}); print(len(mods),"modules of the rules;",len(todo),"to download; not found:",[m for m,v in M.items() if not v]); size=0
    for x,s in ex.map(load,todo):
        if isinstance(s,str): print(x,s)
        else: size+=s
print(size>>20,"MB")

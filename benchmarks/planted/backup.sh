#!/usr/bin/env bash
# Planted external calls: Bash.
set -euo pipefail

API="https://api.example.com"
BACKUP_HOST="backup.example.com"

curl -fsS "$API/orders" -o /tmp/orders.json # EXPECT http
curl -X POST -H 'Content-Type: application/json' -d @/tmp/order.json https://api.example.com/orders # EXPECT http
wget -q https://downloads.example.com/tools/latest.tar.gz -O /tmp/tools.tgz # EXPECT http

psql "postgresql://report@pg.example.com:5432/orders" -c 'SELECT count(*) FROM orders' # EXPECT database
mysql -h mysql.example.com -u report orders < /tmp/report.sql # EXPECT database
mysqldump -h mysql.example.com orders > /tmp/orders.sql # EXPECT database
redis-cli -h cache.example.com ping # EXPECT database

ssh deploy@"$BACKUP_HOST" 'systemctl restart orders' # EXPECT file_transfer
scp /tmp/orders.sql deploy@backup.example.com:/srv/backups/ # EXPECT file_transfer
rsync -az /var/lib/orders/ "deploy@$BACKUP_HOST:/srv/orders/" # EXPECT file_transfer
docker push registry.example.com/orders/api:latest # EXPECT file_transfer

nc -z cache.example.com 6379 # EXPECT socket

if ! curl -fsS "$API/health" > /dev/null; then # EXPECT http
  echo "Orders API is down" | mail -s "Orders alert" ops@example.com # EXPECT mail
fi

aws s3 cp /tmp/orders.sql s3://example-backups/orders/ # EXPECT cloud
gcloud storage cp /tmp/orders.sql gs://example-backups/orders/ # EXPECT cloud
az storage blob upload --account-name examplebackups --container-name orders --file /tmp/orders.sql # EXPECT cloud
npm install --registry https://npm.example.com # EXPECT http

# Nothing below talks to anything outside the program.
echo "Use curl or wget to fetch the report by hand"
tar czf /tmp/orders.tgz /var/lib/orders

# Commands run by another command.
sudo -u postgres psql -h pg.example.com -c 'VACUUM' # EXPECT database
timeout 30 curl -fsS https://api.example.com/ping # EXPECT http
command -v curl > /dev/null

# Packages, versions and containers.
python3 -m pip install --upgrade requests # EXPECT http
nvm install 20 # EXPECT http
docker ps --filter name=orders # EXPECT rpc
docker run --rm alpine:3 sh -c ' # EXPECT file_transfer
  set -e
  apk add --no-cache git # EXPECT http
'

# Commands given indirectly.
retry() { for attempt in 1 2 3; do "$@" && return; sleep 5; done; return 1; }
retry apt-get update # EXPECT http
packages=(install --yes git)
apt-get "${packages[@]}" # EXPECT http
if ! { apt-get update; }; then exit 1; fi # EXPECT http
cat > /tmp/setup.sh <<SETUP
nvm install --lts # EXPECT http
SETUP
./setup-x86_64.exe -q -s https://mirror.example.com/cygwin/ # EXPECT http
./gradlew build # EXPECT process

# Code of another language, and commands named by a variable.
node <<'JS' # ALLOW
require('https').get('https://status.example.com/ping') // EXPECT http
JS
$(command -v curl) -fsS https://api.example.com/health # EXPECT http
$SSH_CMD deploy@backup.example.com uptime # EXPECT file_transfer
yarn --frozen-lockfile # EXPECT http
python3 -c "import urllib.request; urllib.request.urlopen('https://pypi.example.com/simple')" # EXPECT http
sudo apt-get -y install lcov # EXPECT http
gpg --keyserver keyserver.ubuntu.com --recv-keys 7FCC7D46ACCC4CF8 # EXPECT http
fetch_price_list "$region" # EXPECT http

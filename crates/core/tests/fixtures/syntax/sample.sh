#!/bin/bash
source ./lib.sh
. /etc/profile
API="https://api.example.com"
deploy() {
  curl -s -X POST "$API/v1/deploy" -H "Authorization: Bearer $TOKEN"
  /usr/bin/wget https://x.example.com/file.tgz
  ssh -i key deploy@host.internal 'systemctl restart app'
  psql --host=db.internal -U app -c "select 1" | grep 1
  result=$(aws s3 cp a s3://bucket/key)
}
function other { scp f user@h:/tmp; }

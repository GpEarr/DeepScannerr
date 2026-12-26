#!/bin/bash
# curl in a comment
curl -s https://example.com # call: curl
version=$(git ls-remote origin) # call: git
VAR=1 sudo -E /usr/bin/ssh host "uptime" # call: ssh
cat list | xargs wget # call: wget
gpg --batch --recv-keys 1234 # call: gpg
echo "use curl to download" # possible: curl
$tool --fetch # call: program held in a variable or in a string
git status
retry 3 "the page" curl -s https://example.com # call: curl
git -C ~/app pull --ff-only # call: git

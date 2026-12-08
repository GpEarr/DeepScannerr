import os, requests as rq
import urllib.request
from http import client as hc
from smtplib import SMTP
from . import local
API = "https://api.example.com"
class Service(Base):
    def call(self, x):
        rq.get(API + "/users", timeout=3)
        s = rq.Session()
        s.post(url=f"https://x.example.com/{x}")
        urllib.request.urlopen(os.environ["TARGET"])
        subprocess.run(["git", "status"])
async def top(): pass

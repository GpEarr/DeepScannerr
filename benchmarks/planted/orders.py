"""Planted external calls: Python."""
import os
import smtplib
import socket
import sqlite3
import subprocess
from ftplib import FTP
from urllib.request import urlopen

import boto3
import grpc
import httpx
import paramiko
import pika
import psycopg2
import redis
import requests
import requests as rq
from kafka import KafkaProducer
from pymongo import MongoClient
from sqlalchemy import create_engine

API = "https://api.example.com"
TIMEOUT = 5


def fetch_orders(customer):
    response = requests.get(f"{API}/orders/{customer}", timeout=TIMEOUT)  # EXPECT http
    return response.json()


def push_order(order):
    session = requests.Session()  # ALLOW @session
    session.headers["X-App"] = "orders"
    return session.post(API + "/orders", json=order)  # EXPECT http @session


def alias_call():
    return rq.put("https://alias.example.com/v1", data=b"x")  # EXPECT http


def with_client():
    with httpx.Client(base_url="https://internal.example.com") as client:  # ALLOW @httpx
        return client.get("/health")  # EXPECT http @httpx


def raw_url(url):
    return urlopen(url).read()  # EXPECT http


def load_rows(dsn):
    connection = psycopg2.connect(dsn)  # EXPECT database
    cursor = connection.cursor()
    cursor.execute("SELECT id FROM orders")  # ALLOW
    return cursor.fetchall()


def local_cache():
    return sqlite3.connect("/var/lib/orders/cache.db")


def engine():
    return create_engine("sqlite:///orders.db")


def cache():
    return redis.Redis(host="cache.example.com", port=6379)  # EXPECT database


def documents():
    client = MongoClient("mongodb://mongo.example.com:27017")  # EXPECT database
    return client.orders.items


def publish(event):
    producer = KafkaProducer(bootstrap_servers="kafka.example.com:9092")  # EXPECT queue @kafka
    producer.send("orders", event)  # ALLOW @kafka


def enqueue(body):
    parameters = pika.URLParameters("amqp://mq.example.com:5672/")  # ALLOW @amqp
    connection = pika.BlockingConnection(parameters)  # EXPECT queue @amqp
    connection.channel().basic_publish("", "orders", body)  # ALLOW @amqp


def pricing_channel():
    return grpc.insecure_channel("pricing.example.com:50051")  # EXPECT rpc


def probe(host):
    with socket.create_connection((host, 443), timeout=2) as connection:  # EXPECT socket
        connection.sendall(b"ping")  # ALLOW


def upload(path):
    ftp = FTP("ftp.example.com")  # EXPECT file_transfer @ftp
    ftp.login()  # ALLOW @ftp
    with open(path, "rb") as handle:
        ftp.storbinary("STOR " + os.path.basename(path), handle)  # ALLOW @ftp


def remote_shell(host):
    client = paramiko.SSHClient()  # ALLOW @ssh
    client.connect(host, username="deploy")  # EXPECT file_transfer @ssh
    client.exec_command("uptime")  # ALLOW @ssh


def archive(directory):
    subprocess.run(["tar", "czf", "/tmp/orders.tgz", directory], check=True)  # EXPECT process


def legacy_shell(command):
    return os.system(command)  # EXPECT process


def notify(message):
    with smtplib.SMTP("smtp.example.com", 587) as server:  # EXPECT mail @smtp
        server.sendmail("orders@example.com", ["ops@example.com"], message)  # ALLOW @smtp


def store_invoice(body):
    s3 = boto3.client("s3")  # EXPECT cloud @s3
    s3.put_object(Bucket="invoices", Key="latest.pdf", Body=body)  # ALLOW @s3


# Nothing below talks to anything outside the program.
def in_process(app):
    return httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://orders.example.com")


def not_external(settings, registry):
    timeout = settings.get("timeout")
    registry.connect("orders", fetch_orders)
    return os.path.join("/var/lib/orders", str(timeout))


def host_name():
    return socket.getfqdn()  # EXPECT socket


BROKER_URL = "amqp://mq.example.com:5672/orders"  # EXPECT queue


class Store:
    def __init__(self):
        self._lib = redis
        self._client = self._lib.Redis

    def client(self, pool):
        return self._client(connection_pool=pool)  # EXPECT database

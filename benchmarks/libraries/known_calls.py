import pandas as pd
pd.read_sql("select 1", conn)
pd.read_sql_query("select 1", conn)
pd.read_sql_table("t", conn)
pd.read_gbq("x")
pd.read_html(u)
pd.read_csv(u)
pd.read_json(u)
pd.read_parquet(u)
pd.read_excel(u)
pd.DataFrame(x).to_sql("t", conn)
pd.DataFrame(x).to_gbq("t")
from django.core.mail import send_mail, EmailMessage, mail_admins
send_mail(a, b, c, d)
EmailMessage(a).send()
mail_admins(a, b)
from django.db import connection, transaction
connection.cursor()
transaction.atomic()
from transformers import AutoModel, pipeline, AutoTokenizer
AutoModel.from_pretrained("bert")
pipeline("x")
AutoTokenizer.from_pretrained("x").push_to_hub("y")
import nltk
nltk.download("punkt")
import spacy
spacy.cli.download("en")
from tornado.httpclient import AsyncHTTPClient, HTTPClient
AsyncHTTPClient().fetch("http://x")
HTTPClient().fetch(u)
import tornado.websocket
tornado.websocket.websocket_connect(u)
from sqlalchemy import create_engine
create_engine(u)
create_engine(u).connect()
from sqlalchemy.orm import Session
Session(e).commit()
Session(e).scalars(q)
Session(e).get(a, b)
import wandb
wandb.init(project=x)
wandb.log(d)
wandb.login()
wandb.Api().run(x)
import mlflow
mlflow.log_metric("a", 1)
mlflow.start_run()
mlflow.set_tracking_uri(u)
mlflow.register_model(a, b)
from datasets import load_dataset
load_dataset("x")
load_dataset("x").push_to_hub("y")
import dns.resolver
dns.resolver.resolve("x")
dns.resolver.query("x")
import celery
celery.Celery("x").send_task("y")
import feedparser
feedparser.parse(u)
import scrapy
scrapy.Request(u)
import jwt
jwt.PyJWKClient(u).get_signing_key(k)
from langchain.chat_models import init_chat_model
init_chat_model("x").invoke("y")
from langchain_community.document_loaders import WebBaseLoader
WebBaseLoader(u).load()
from web3 import Web3
Web3(Web3.HTTPProvider(u)).eth.get_balance(a)
from peewee import PostgresqlDatabase
PostgresqlDatabase(x).connect()
import polars as pl
pl.read_database(q, c)
pl.read_csv(u)
pl.scan_parquet(u)
import scapy.all
scapy.all.sr1(p)
scapy.all.send(p)
scapy.all.sniff()
import dask.dataframe as dd
dd.read_csv(u)
import pygit2
pygit2.clone_repository(u, p)
import torch
torch.hub.load(a, b)
import torchvision
torchvision.datasets.MNIST(x, download=True)
torchvision.models.resnet50(pretrained=True)
import discord
discord.Client().run(t)
import timm
timm.create_model("x", pretrained=True)
import ultralytics
ultralytics.YOLO("yolo.pt")
import pytesseract
pytesseract.image_to_string(i)
import graphviz
graphviz.Digraph().render(x)
import grpc
grpc.insecure_channel(a)
grpc.aio.secure_channel(a, c)
from litellm import completion
completion(model=x)
import ccxt
ccxt.binance().fetch_ticker(x)
from sentence_transformers import SentenceTransformer
SentenceTransformer("x")
import fsspec
fsspec.open(u)
import pypandoc
pypandoc.convert_file(a, b)
import moviepy.editor
moviepy.editor.VideoFileClip(a).write_videofile(b)

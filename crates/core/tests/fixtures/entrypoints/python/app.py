import argparse

import click
import schedule
import pika
import requests
from celery import shared_task
from flask import Flask
from fastapi import APIRouter

app = Flask(__name__)
router = APIRouter()


@app.route("/orders", methods=["GET", "POST"])
def orders():
    return requests.get("/internal", timeout=3)


@router.get("/items/{item_id}")
async def read_item(item_id: int):
    return {}


@click.command()
@click.option("--force")
def init_db(force):
    pass


@shared_task(name="invoices.send")
def send_invoice(invoice_id):
    pass


def nightly():
    pass


def on_message(channel, method, properties, body):
    pass


def health():
    return "ok"


def not_routes(session, headers):
    # Requests, not routes: nothing below is an entrypoint.
    session.get("/remote", headers)
    return requests.post("/internal", data=headers)


app.add_url_rule("/health", view_func=health)
schedule.every().day.at("02:00").do(nightly)
channel = pika.BlockingConnection().channel()
channel.basic_consume(queue="orders", on_message_callback=on_message)

parser = argparse.ArgumentParser()
commands = parser.add_subparsers()
commands.add_parser("export")

if __name__ == "__main__":
    app.run()

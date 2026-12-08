from flask import Flask
from store import load, save

app = Flask(__name__)


@app.route("/orders")
def orders():
    return load("orders")


@app.route("/orders", methods=["POST"])
def create():
    save("orders", {})
    return "ok"


def unused():
    return 1

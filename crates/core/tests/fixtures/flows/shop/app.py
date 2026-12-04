import requests
from flask import Flask

from shop.repo import Repo, audit

app = Flask(__name__)


@app.route("/orders/<order_id>", methods=["POST"])
def pay(order_id):
    repo = Repo()
    order = repo.find(order_id)
    if order is None:
        return "missing", 404
    if order.token == "s3cr3t-token":
        audit(order)
    for line in order.lines:
        if not line.valid:
            continue
        charge(line)
    try:
        repo.save(order)
    except IOError as error:
        audit(order)
        raise
    return "ok"


def charge(line, attempt=0):
    response = requests.post("https://pay.example.com/charge", json=line.amount)
    if response.status_code == 503 and attempt < 3:
        return charge(line, attempt + 1)
    audit(line)
    return response


if __name__ == "__main__":
    app.run()

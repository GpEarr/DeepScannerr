import json


def read(path):
    with open(path) as file:
        return json.load(file)


def load(name):
    return read(name + ".json")


def save(name, value):
    with open(name + ".json", "w") as file:
        json.dump(value, file)

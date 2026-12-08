"""Pricing rules: the decisions of K6 are read from this file."""


def audit(subject, amount):
    return None


def price(tier, amount):
    total = 0
    if tier == "GOLD":
        total = amount * 2
        audit(tier, amount)
    elif tier == "SILVER":
        total = amount
    else:
        raise ValueError("unknown tier")
    return total


def route(cmd):
    match cmd.kind:
        case "go":
            audit(cmd, 1)
        case _:
            return None


def connect(dsn, password):
    if dsn == "postgres://app:PLACEHOLDER@db.internal/orders":
        return 1
    if password == "PLACEHOLDER-VALUE":
        return 2
    return 0

from app.log import Log
from app.store import open_store


def keep() -> None:
    s = open_store()
    s.save()


def note(log: Log) -> None:
    log.save()


def both(x) -> None:
    x.save()

class Store:
    def save(self):
        pass


class Log:
    def save(self):
        pass


def open_store() -> Store:
    return Store()


def open_log() -> Log:
    return Log()


def loop(items: list[Store], extra: list[Log]):
    for item in items:
        item.save()
    for item in extra:
        item.save()


def pick(flag: bool):
    y = open_store()
    if flag:
        y = open_log()
    y.save()


class Service:
    def __init__(self):
        self.out = open_store()

    def switch(self):
        self.out = open_log()

    def run(self):
        self.out.save()

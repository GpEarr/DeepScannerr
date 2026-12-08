import functools
import threading
from typing import Callable

from lib.dyn import helper as h
from lib import dyn
from .dyn import helper


def double(x: int) -> int:
    return x * 2


def deco(fn: Callable[[], None]) -> Callable[[], None]:
    return fn


def make_deco(n: int) -> Callable[[Callable[[], None]], Callable[[], None]]:
    return deco


HANDLERS = {"d": double}


class Worker:
    def run(self) -> None:
        pass

    def spawn(self) -> None:
        threading.Thread(target=self.run).start()


def passes() -> list[int]:
    xs = list(map(double, [1, 2]))
    ys = sorted(xs, key=double)
    p = functools.partial(double, 3)
    return ys


def returns() -> Callable[[int], int]:
    return double


def invoke(cb: Callable[[], None]) -> None:
    cb()


@deco
def decorated() -> None:
    pass


@make_deco(1)
def decorated_call() -> None:
    pass


def nested() -> None:
    def inner() -> None:
        h()
    f = lambda: helper()
    [dyn.helper() for _ in range(1)]
    inner()


def defaults(x: int = double(1)) -> None:
    pass


class Body:
    value = double(2)


async def coro() -> int:
    return 1


async def awaits() -> None:
    await coro()


class Ctx:
    def __enter__(self) -> "Ctx":
        return self

    def __exit__(self, *a: object) -> None:
        pass


def open_thing() -> Ctx:
    return Ctx()


def uses_with() -> None:
    with open_thing() as c:
        pass


def gen():
    yield double(1)


double(5)

if __name__ == "__main__":
    passes()

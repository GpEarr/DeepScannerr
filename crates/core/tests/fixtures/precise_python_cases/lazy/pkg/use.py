from typing import overload
from . import lazy


def plain(fn):
    return fn


@plain
def wrapped() -> None:
    pass


def real() -> None:
    pass


class Conv:
    @overload
    def conv(self, x: int) -> int: ...
    @overload
    def conv(self, x: str) -> str: ...
    def conv(self, x):
        return x

    def go(self) -> None:
        self.conv(1)


def caller() -> None:
    lazy.anything()
    lazy.real()
    wrapped()
    real()

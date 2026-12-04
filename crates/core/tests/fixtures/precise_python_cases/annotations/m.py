from typing import Annotated


class Range:
    def __init__(self, low: int) -> None:
        self.low = low


def make(n: int) -> int:
    return n


def helper(x: int) -> int:
    return x


def other() -> int:
    return 1


def shown(x: int) -> str:
    return f"{helper(x)} and {helper(x)!r:>{other()}}"


def annotated(x: Annotated[int, make(1), Range(2)]) -> None:
    y: Annotated[int, make(2)] = 3
    helper(y)

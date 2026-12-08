from abc import ABC, abstractmethod
from typing import overload, Callable


class Shape(ABC):
    def __init__(self, name: str) -> None:
        self.name = name

    @abstractmethod
    def area(self) -> float: ...

    def describe(self) -> str:
        return self.name + str(self.area())

    @classmethod
    def unit(cls) -> "Shape":
        return cls.make()

    @classmethod
    def make(cls) -> "Shape":
        return Square(1.0)

    @staticmethod
    def zero() -> int:
        return 0


class Square(Shape):
    def __init__(self, side: float) -> None:
        super().__init__("square")
        self.side = side

    def area(self) -> float:
        return self.side * self.side


class Circle(Shape):
    def area(self) -> float:
        return 3.14


@overload
def conv(x: int) -> int: ...
@overload
def conv(x: str) -> str: ...
def conv(x):
    return x


def apply(f: Callable[[int], int]) -> int:
    return f(1)

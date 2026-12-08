import sys


class Shape:
    def area(self) -> int:
        return 0

    def describe(self) -> int:
        return self.area()


class Circle(Shape):
    def area(self) -> int:
        return 3


if sys.version_info < (3, 0):
    class OldShape(Shape):
        def area(self) -> int:
            return 4

    def old() -> int:
        return OldShape().area()

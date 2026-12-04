from .shapes import Shape


class Disc(Shape):
    def __init__(self) -> None:
        super().__init__("disc")

    def area(self) -> float:
        return 3.0

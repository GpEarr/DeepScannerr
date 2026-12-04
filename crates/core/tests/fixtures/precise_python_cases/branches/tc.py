from typing import TYPE_CHECKING

if TYPE_CHECKING:
    def checked(x: int) -> int: ...
else:
    def checked(x):
        return x


def run() -> int:
    return checked(1)

class Tree:
    def __init__(self) -> None:
        pass


class Oak(Tree):
    def __init__(self) -> None:
        super().__init__()


Wood = Tree


def plant() -> Tree:
    return Wood()


def grow(kind: type[Tree]) -> Tree:
    return kind()

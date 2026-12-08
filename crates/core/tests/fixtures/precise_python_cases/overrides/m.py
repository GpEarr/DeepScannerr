class Base:
    def render(self) -> str:
        return "base"


class Page(Base):
    pass


class CacheMixin(Base):
    def render(self) -> str:
        return "cache"


class CachedPage(CacheMixin, Page):
    pass


def get_page() -> Page:
    return CachedPage()


def draw2() -> None:
    p = get_page()
    p.render()


class Node:
    def __init__(self) -> None:
        self.depth = 0


class Tagged:
    def __init__(self) -> None:
        self.tag = ""


class Leaf(Tagged, Node):
    pass


def build(kind: type[Node]) -> Node:
    return kind()

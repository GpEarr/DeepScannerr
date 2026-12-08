class Base:
    def __init__(self) -> None:
        self.ready = True

    def m(self) -> int:
        return 0


class LogMixin:
    def __init__(self) -> None:
        super().__init__()


class Model(LogMixin, Base):
    pass


class X(Base):
    def m(self) -> int:
        return super().m()


class Y(Base):
    def m(self) -> int:
        return 1


class Z(X, Y):
    pass

class A:
    def m(self) -> 'A':
        return self

def f(a: A):
    (a
      .m()
      .m())
    a.m(
    )
    x = [
      f(a)]

@staticmethod
@property
def h(): pass

async def k(): await k()

def one(): pass; one()

from contextlib import contextmanager
@contextmanager
def tagged(name):
    print(f"<{name}>")
    yield name.upper()
    print(f"</{name}>")
with tagged("b") as n:
    print(n)

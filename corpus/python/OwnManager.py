class Timer:
    def __init__(self, name):
        self.name = name
    def __enter__(self):
        print("start", self.name)
        return self
    def __exit__(self, kind, value, trace):
        print("stop", self.name)
        return False
with Timer("a") as t:
    print("in", t.name)

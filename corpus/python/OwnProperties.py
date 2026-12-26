class Temp:
    def __init__(self, c: float):
        self._c = c
    @property
    def f(self):
        return self._c * 9 / 5 + 32
    @f.setter
    def f(self, v):
        self._c = (v - 32) * 5 / 9
    @classmethod
    def of_f(cls, f):
        t = cls(0.0)
        t.f = f
        return t
    @staticmethod
    def name():
        return "temp"
t = Temp.of_f(212)
print(t.f, t._c, Temp.name())

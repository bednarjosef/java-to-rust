class AppError(Exception):
    def __init__(self, message, code):
        super().__init__(message)
        self.code = code
def f(x):
    try:
        if x == 0:
            raise AppError("zero", 3)
        return 10 // (x - 1)
    except ZeroDivisionError as e:
        print("div", e)
        return -1
    else:
        print("never")
    finally:
        print("done", x)
for i in range(3):
    try:
        print(f(i))
    except AppError as e:
        print(e, e.code)
try:
    int("x1")
except (ValueError, TypeError) as e:
    print(type(e).__name__, e)
try:
    {}["k"]
except KeyError as e:
    print("key", e)
assert 1 + 1 == 2, "math"

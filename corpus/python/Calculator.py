"""A calculator: tokens from a generator, a recursive parser, variables and functions."""
import math


class CalcError(Exception):
    pass


FUNCTIONS = {"sqrt": math.sqrt, "abs": abs, "sin": math.sin}


def tokenize(text):
    i = 0
    while i < len(text):
        c = text[i]
        if c.isspace():
            i += 1
        elif c.isdigit() or c == ".":
            start = i
            while i < len(text) and (text[i].isdigit() or text[i] == "."):
                i += 1
            yield "number", text[start:i]
        elif c.isalpha():
            start = i
            while i < len(text) and text[i].isalnum():
                i += 1
            yield "name", text[start:i]
        elif c in "+-*/^()=":
            yield "op", c
            i += 1
        else:
            raise CalcError(f"unexpected {c!r} at {i}")
    yield "end", ""


class Parser:
    def __init__(self, text, variables):
        self.tokens = list(tokenize(text))
        self.pos = 0
        self.variables = variables

    def peek(self):
        return self.tokens[self.pos]

    def next(self):
        token = self.tokens[self.pos]
        self.pos += 1
        return token

    def accept(self, op):
        kind, value = self.peek()
        if kind == "op" and value == op:
            self.pos += 1
            return True
        return False

    def expect(self, op):
        if not self.accept(op):
            raise CalcError(f"expected {op!r}, got {self.peek()[1]!r}")

    def statement(self):
        kind, name = self.peek()
        if kind == "name" and self.tokens[self.pos + 1] == ("op", "="):
            self.pos += 2
            value = self.sum()
            self.variables[name] = value
        else:
            value = self.sum()
        if self.peek()[0] != "end":
            raise CalcError(f"unexpected {self.peek()[1]!r}")
        return value

    def sum(self):
        value = self.product()
        while True:
            if self.accept("+"):
                value += self.product()
            elif self.accept("-"):
                value -= self.product()
            else:
                return value

    def product(self):
        value = self.power()
        while True:
            if self.accept("*"):
                value *= self.power()
            elif self.accept("/"):
                divisor = self.power()
                if divisor == 0:
                    raise CalcError("division by zero")
                value /= divisor
            else:
                return value

    def power(self):
        base = self.atom()
        if self.accept("^"):
            return base ** self.power()
        return base

    def atom(self):
        kind, value = self.next()
        if kind == "number":
            return float(value)
        if kind == "name":
            if self.accept("("):
                if value not in FUNCTIONS:
                    raise CalcError(f"no function {value}")
                argument = self.sum()
                self.expect(")")
                return FUNCTIONS[value](argument)
            if value not in self.variables:
                raise CalcError(f"no variable {value}")
            return self.variables[value]
        if value == "(":
            inner = self.sum()
            self.expect(")")
            return inner
        if value == "-":
            return -self.atom()
        raise CalcError(f"unexpected {value!r}")


def evaluate(line, variables):
    return Parser(line, variables).statement()


if __name__ == "__main__":
    variables = {"pi": math.pi}
    for line in ["1 + 2 * 3", "(1 + 2) * 3", "x = 2 ^ 3 ^ 2", "x / 4", "-x + 1", "sqrt(16) + abs(-3)", "2 * (3 + 4",
                 "y + 1", "1 / 0", "7 % 2", "r = 3", "pi * r ^ 2", "foo(1)", "1 2"]:
        try:
            print(f"{line} = {evaluate(line, variables):g}")
        except CalcError as e:
            print(f"{line}: error: {e}")
    print(sorted(variables))

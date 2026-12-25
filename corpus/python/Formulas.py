"""A tokenizer, a recursive descent parser and an evaluator for small formulas."""
from abc import ABC, abstractmethod
from dataclasses import dataclass


class FormulaError(Exception):
    pass


@dataclass(frozen=True)
class Token:
    kind: str
    text: str
    position: int


class Expression(ABC):
    @abstractmethod
    def value(self, names: dict[str, float]) -> float: ...

    @abstractmethod
    def show(self) -> str: ...


class Number(Expression):
    def __init__(self, number: float) -> None:
        self.number = number

    def value(self, names: dict[str, float]) -> float:
        return self.number

    def show(self) -> str:
        return str(self.number)


class Name(Expression):
    def __init__(self, name: str) -> None:
        self.name = name

    def value(self, names: dict[str, float]) -> float:
        if self.name not in names:
            raise FormulaError(f"{self.name!r} has no value")
        return names[self.name]

    def show(self) -> str:
        return self.name


class Negative(Expression):
    def __init__(self, of: Expression) -> None:
        self.of = of

    def value(self, names: dict[str, float]) -> float:
        return -self.of.value(names)

    def show(self) -> str:
        return f"(-{self.of.show()})"


class Binary(Expression):
    def __init__(self, sign: str, left: Expression, right: Expression) -> None:
        self.sign = sign
        self.left = left
        self.right = right

    def value(self, names: dict[str, float]) -> float:
        a = self.left.value(names)
        b = self.right.value(names)
        if self.sign == "+":
            return a + b
        elif self.sign == "-":
            return a - b
        elif self.sign == "*":
            return a * b
        elif self.sign == "/":
            return a / b
        return a ** b

    def show(self) -> str:
        return f"({self.left.show()} {self.sign} {self.right.show()})"


def tokenize(text: str) -> list[Token]:
    tokens: list[Token] = []
    i = 0
    while i < len(text):
        c = text[i]
        if c.isspace():
            i += 1
        elif c.isdigit():
            start = i
            while i < len(text) and (text[i].isdigit() or text[i] == "."):
                i += 1
            tokens.append(Token("number", text[start:i], start))
        elif c.isalpha():
            start = i
            while i < len(text) and text[i].isalnum():
                i += 1
            tokens.append(Token("name", text[start:i], start))
        elif c in "+-*/^()":
            tokens.append(Token("sign", c, i))
            i += 1
        else:
            raise FormulaError(f"unexpected {c!r} at {i}")
    tokens.append(Token("end", "", len(text)))
    return tokens


class Parser:
    LEVELS = {"+": 1, "-": 1, "*": 2, "/": 2, "^": 3}

    def __init__(self, tokens: list[Token]) -> None:
        self.tokens = tokens
        self.at = 0

    def peek(self) -> Token:
        return self.tokens[self.at]

    def next(self) -> Token:
        token = self.tokens[self.at]
        self.at += 1
        return token

    def expression(self, level: int = 1) -> Expression:
        left = self.unary()
        while self.peek().kind == "sign" and Parser.LEVELS.get(self.peek().text, 0) >= level:
            sign = self.next().text
            own = Parser.LEVELS[sign]
            right = self.expression(own if sign == "^" else own + 1)
            left = Binary(sign, left, right)
        return left

    def unary(self) -> Expression:
        token = self.next()
        if token.text == "-":
            return Negative(self.unary())
        if token.text == "(":
            inside = self.expression()
            closing = self.next()
            if closing.text != ")":
                raise FormulaError(f"expected ) at {closing.position}")
            return inside
        if token.kind == "number":
            return Number(float(token.text))
        if token.kind == "name":
            return Name(token.text)
        raise FormulaError(f"unexpected {token.text or 'end'} at {token.position}")


def evaluate(text: str, names: dict[str, float]) -> str:
    try:
        parser = Parser(tokenize(text))
        tree = parser.expression()
        if parser.peek().kind != "end":
            raise FormulaError(f"unexpected {parser.peek().text} at {parser.peek().position}")
        return f"{tree.show()} = {tree.value(names)}"
    except FormulaError as e:
        return f"error: {e}"
    except ZeroDivisionError as e:
        return f"cannot divide: {e}"


def main() -> None:
    names = {"x": 3.0, "half": 0.5}
    for text in ["1 + 2 * 3", "(1 + 2) * 3", "2 ^ 3 ^ 2", "-x * (half - 2)", "10 / 4 / 5", "1 / (x - 3)",
                 "2 * y", "3 $ 4", "(1 + 2", "4 5", "", "1e3"]:
        print(f"{text:18} {evaluate(text, names)}")
    print(tokenize("a+1")[:2])


main()

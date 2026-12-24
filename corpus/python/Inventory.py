"""Reads orders from lines of text and reports on the stock, with errors for bad lines."""


class ParseError(Exception):
    def __init__(self, line: int, reason: str) -> None:
        super().__init__(f"line {line}: {reason}")
        self.line = line


class Item:
    def __init__(self, name: str, count: int, price: float) -> None:
        self.name = name
        self.count = count
        self.price = price

    def value(self) -> float:
        return self.count * self.price

    def __repr__(self) -> str:
        return f"Item({self.name!r}, {self.count}, {self.price})"


ORDERS = """
apple, 10, 0.5
pear, 4, 0.75
apple, -3, 0.5
nut, many, 0.01
plum, 7
kiwi, 12, 0.3

pear, -9, 0.75
"""


def parse(number: int, line: str) -> Item:
    parts = [p.strip() for p in line.split(",")]
    if len(parts) != 3:
        raise ParseError(number, f"{len(parts)} parts instead of 3")
    name, count, price = parts
    try:
        return Item(name, int(count), float(price))
    except ValueError as e:
        raise ParseError(number, str(e))


def apply(stock: dict[str, Item], order: Item) -> None:
    if order.name not in stock:
        stock[order.name] = order
        return
    item = stock[order.name]
    if item.count + order.count < 0:
        raise ValueError(f"only {item.count} of {item.name} left")
    item.count += order.count


def main() -> None:
    stock: dict[str, Item] = {}
    problems = []
    for number, line in enumerate(ORDERS.splitlines(), 1):
        if not line:
            continue
        try:
            apply(stock, parse(number, line))
        except ParseError as e:
            problems.append((e.line, str(e)))
        except ValueError as e:
            problems.append((number, f"refused: {e}"))
    for name in sorted(stock):
        item = stock[name]
        print(f"{name:10}|{item.count:5d}|{item.price:8.2f}|{item.value():>10.3f}")
    print(list(stock.values()))
    for line_number, text in problems:
        print(line_number, text)
    print(max(stock.values(), key=lambda i: i.value()).name)
    try:
        print(stock["fig"].count)
    except KeyError as e:
        print("missing", e)
    numbers = [3, 1, 2]
    try:
        print(numbers[5])
    except IndexError as e:
        print(e)
    try:
        print(10 // (numbers[0] - 3))
    except ZeroDivisionError as e:
        print(e)
    raise ParseError(99, "the end")


main()

"""Data classes as keys and in order, a dict of lists, a small state machine."""
from collections import Counter, defaultdict
from dataclasses import dataclass
from enum import Enum


class State(Enum):
    NEW = "new"
    PAID = "paid"
    SENT = "sent"
    CANCELLED = "cancelled"


NEXT: dict[State, list[State]] = {
    State.NEW: [State.PAID, State.CANCELLED],
    State.PAID: [State.SENT, State.CANCELLED],
    State.SENT: [],
    State.CANCELLED: [],
}


class IllegalMove(Exception):
    def __init__(self, start: State, end: State) -> None:
        super().__init__(f"{start.value} -> {end.value}")
        self.start = start


@dataclass(frozen=True, order=True)
class Version:
    major: int
    minor: int = 0

    def __str__(self) -> str:
        return f"v{self.major}.{self.minor}"


@dataclass
class Order:
    number: int
    customer: str
    amounts: list[float]
    state: State = State.NEW

    @property
    def total(self) -> float:
        return sum(self.amounts, 0.0)

    def move(self, state: State) -> None:
        if state not in NEXT[self.state]:
            raise IllegalMove(self.state, state)
        self.state = state


def main() -> None:
    orders = [
        Order(1, "ada", [10.0, 2.5]),
        Order(2, "bob", [99.99]),
        Order(3, "ada", [1.0, 1.0, 1.0]),
        Order(4, "eve", []),
    ]
    orders[0].move(State.PAID)
    orders[0].move(State.SENT)
    orders[1].move(State.CANCELLED)
    for order, state in ((orders[0], State.PAID), (orders[2], State.PAID), (orders[3], State.SENT)):
        try:
            order.move(state)
            print(f"order {order.number} is {order.state.value}")
        except IllegalMove as e:
            print(f"order {order.number} cannot move: {e} (it was {e.start.name})")
    by_customer = defaultdict(list)
    for order in orders:
        by_customer[order.customer].append(order.number)
    print(dict(by_customer), len(by_customer))
    totals = {o.number: o.total for o in orders if o.amounts}
    print(totals, sum(totals.values(), 0.0))
    print(Counter(o.state.value for o in orders).most_common(1))
    print(orders[2])
    print(orders[2] == Order(3, "ada", [1.0, 1.0, 1.0], State.PAID), orders[2] == orders[3])
    versions = [Version(1, 10), Version(1, 2), Version(0, 9), Version(2)]
    print([str(v) for v in sorted(versions)], max(versions), Version(1, 2) < Version(1, 10))
    names = {Version(1, 2): "old", Version(2): "new"}
    print(names[Version(2, 0)], Version(1, 3) in names, names)
    largest = max(orders, key=lambda o: o.total)
    print(largest.customer, f"{largest.total:,.2f}", f"{1234567.891:,.1f}", f"{1234567:,}", f"{255:08b}", f"{255:x}")


if __name__ == "__main__":
    main()

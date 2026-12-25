"""A small simulation: customers arrive at a bank and wait for one of its tellers."""
from __future__ import annotations

import heapq
from collections import deque
from dataclasses import dataclass, field


class Random:
    """A linear congruential generator, so that every run is the same."""

    def __init__(self, seed: int) -> None:
        self.state = seed

    def below(self, n: int) -> int:
        self.state = (self.state * 1103515245 + 12345) % 2147483648
        return self.state // 65536 % n


@dataclass
class Customer:
    number: int
    arrived: int
    work: int


@dataclass
class Teller:
    name: str
    served: int = 0
    busy_time: int = 0
    current: Customer | None = None
    log: list[int] = field(default_factory=list)

    def take(self, customer: Customer, now: int) -> int:
        self.current = customer
        self.busy_time += customer.work
        return now + customer.work

    def finish(self) -> None:
        if self.current is not None:
            self.log.append(self.current.number)
            self.served += 1
        self.current = None


class Bank:
    def __init__(self, tellers: int, seed: int) -> None:
        self.tellers = [Teller(f"T{i + 1}") for i in range(tellers)]
        self.queue: deque[Customer] = deque()
        self.random = Random(seed)
        self.events: list[tuple[int, int, str, int]] = []
        self.counter = 0
        self.waits: list[int] = []
        self.longest = 0

    def schedule(self, time: int, kind: str, who: int) -> None:
        self.counter += 1
        heapq.heappush(self.events, (time, self.counter, kind, who))

    def assign(self, now: int) -> None:
        for i, teller in enumerate(self.tellers):
            if teller.current is None and self.queue:
                customer = self.queue.popleft()
                self.waits.append(now - customer.arrived)
                self.schedule(teller.take(customer, now), "done", i)

    def run(self, customers: int) -> int:
        time = 0
        for n in range(customers):
            time += self.random.below(4)
            self.schedule(time, "arrive", n)
        now = 0
        while self.events:
            now, _, kind, who = heapq.heappop(self.events)
            if kind == "arrive":
                self.queue.append(Customer(who, now, 2 + self.random.below(7)))
                self.longest = max(self.longest, len(self.queue))
            else:
                self.tellers[who].finish()
            self.assign(now)
        return now


def main() -> None:
    for tellers in range(1, 5):
        bank = Bank(tellers, 42)
        end = bank.run(40)
        average = sum(bank.waits) / len(bank.waits)
        print(f"{tellers} tellers: done at {end}, longest queue {bank.longest}, average wait {average:.2f}, worst {max(bank.waits)}")
        for t in bank.tellers:
            print(f"  {t.name}: {t.served:2d} served, busy {t.busy_time / end:6.1%}, first {t.log[:5]}")
    print(Customer(1, 2, 3), Teller("X"))


if __name__ == "__main__":
    main()

"""A small simulation of a shop: arrivals, queues, a clock, events in a heap."""
import heapq
import random
from collections import deque
from dataclasses import dataclass, field
from typing import Optional


@dataclass(order=True)
class Event:
    time: int
    kind: str = field(compare=False)
    customer: Optional["Customer"] = field(default=None, compare=False)


@dataclass
class Customer:
    name: str
    items: int
    arrived: int = 0
    served: int | None = None

    @property
    def waited(self) -> int:
        return (self.served or 0) - self.arrived


class Till:
    speed = 2

    def __init__(self, name):
        self.name = name
        self.queue = deque()
        self.current = None
        self.total = 0

    def add(self, customer):
        self.queue.append(customer)

    def load(self):
        return len(self.queue) + (1 if self.current else 0)

    def start_next(self, now):
        if self.current is not None or not self.queue:
            return None
        customer = self.queue.popleft()
        customer.served = now
        self.current = customer
        return now + max(1, customer.items // self.speed)

    def finish(self):
        customer, self.current = self.current, None
        self.total += customer.items
        return customer


class Shop:
    def __init__(self, tills):
        self.tills = tills
        self.events = []
        self.clock = 0
        self.log = []
        self.done = []

    def schedule(self, time, kind, customer=None):
        heapq.heappush(self.events, Event(time, kind, customer))

    def run(self, until=100):
        busy = {}
        while self.events and self.clock < until:
            event = heapq.heappop(self.events)
            self.clock = event.time
            if event.kind == "arrive":
                event.customer.arrived = self.clock
                till = min(self.tills, key=lambda t: t.load())
                till.add(event.customer)
                self.log.append(f"{self.clock:3}: {event.customer.name} goes to till {till.name}")
            else:
                for till in self.tills:
                    if busy.get(till.name) == self.clock:
                        customer = till.finish()
                        self.done.append(customer)
                        del busy[till.name]
            for till in self.tills:
                end = till.start_next(self.clock)
                if end is not None:
                    busy[till.name] = end
                    self.schedule(end, "finish")


def main():
    rng = random.Random(42)
    assert 0 <= rng.random() < 1
    shop = Shop([Till("A"), Till("B")])
    names = "ada bob cid dan eve fay".split()
    for i, name in enumerate(names):
        shop.schedule(i * 2 + 1, "arrive", Customer(name.capitalize(), items=(i * 7) % 11 + 1))
    shop.run()
    print("\n".join(shop.log))
    for c in sorted(shop.done, key=lambda c: (-c.waited, c.name)):
        print(f"{c.name:<5} waited {c.waited}")
    print({t.name: t.total for t in shop.tills}, "at", shop.clock)
    print(Customer("Zed", 3))


if __name__ == "__main__":
    main()

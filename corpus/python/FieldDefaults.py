from dataclasses import dataclass, field


@dataclass(order=True)
class Event:
    time: int
    kind: str = field(compare=False)
    tags: list = field(default_factory=list, compare=False, repr=False)
    seen: bool = field(default=False, init=False)


a, b = Event(3, "x"), Event(3, "y", ["q"])
print(a == b, a, b < Event(4, "z"), b.seen, b.tags)

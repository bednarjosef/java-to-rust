from typing import Optional, Union, Callable, Iterator, Any, TypeVar, Generic, Protocol
T = TypeVar("T")
class Stack(Generic[T]):
    def __init__(self) -> None:
        self.items: list[T] = []
    def push(self, x: T) -> None:
        self.items.append(x)
    def pop(self) -> Optional[T]:
        return self.items.pop() if self.items else None
    def __len__(self) -> int:
        return len(self.items)
s: Stack[int] = Stack()
s.push(1); s.push(2)
print(s.pop(), len(s), s.pop(), s.pop())
def apply(f: Callable[[int], int], n: int) -> int:
    return f(n)
print(apply(lambda x: x + 1, 4))

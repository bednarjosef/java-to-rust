"""A binary search tree and a linked list, whose links can be None."""
from typing import Optional


class Node:
    def __init__(self, key: int, value: str) -> None:
        self.key = key
        self.value = value
        self.left: Optional["Node"] = None
        self.right: Optional["Node"] = None


class Tree:
    def __init__(self) -> None:
        self.root: Optional[Node] = None
        self.size = 0

    def __len__(self) -> int:
        return self.size

    def __contains__(self, key: int) -> bool:
        return self.find(key) is not None

    def insert(self, key: int, value: str) -> None:
        if self.root is None:
            self.root = Node(key, value)
            self.size += 1
            return
        node = self.root
        while True:
            if key == node.key:
                node.value = value
                return
            if key < node.key:
                if node.left is None:
                    node.left = Node(key, value)
                    break
                node = node.left
            else:
                if node.right is None:
                    node.right = Node(key, value)
                    break
                node = node.right
        self.size += 1

    def find(self, key: int) -> Optional[str]:
        node = self.root
        while node is not None:
            if key == node.key:
                return node.value
            node = node.left if key < node.key else node.right
        return None

    def height(self) -> int:
        return height(self.root)

    def items(self) -> list[tuple[int, str]]:
        out: list[tuple[int, str]] = []
        collect(self.root, out)
        return out


def height(node: Optional[Node]) -> int:
    if node is None:
        return 0
    return 1 + max(height(node.left), height(node.right))


def collect(node: Optional[Node], out: list[tuple[int, str]]) -> None:
    if node:
        collect(node.left, out)
        out.append((node.key, node.value))
        collect(node.right, out)


class Link:
    def __init__(self, value: int, next: Optional["Link"] = None) -> None:
        self.value = value
        self.next = next


def build(values: list[int]) -> Optional[Link]:
    head: Optional[Link] = None
    for v in reversed(values):
        head = Link(v, head)
    return head


def reverse(head: Optional[Link]) -> Optional[Link]:
    before: Optional[Link] = None
    while head is not None:
        after = head.next
        head.next = before
        before = head
        head = after
    return before


def show(head: Optional[Link]) -> str:
    parts: list[str] = []
    while head:
        parts.append(str(head.value))
        head = head.next
    return " -> ".join(parts) if parts else "(empty)"


def main() -> None:
    tree = Tree()
    words = ["mango", "fig", "pear", "apple", "kiwi", "plum", "banana", "cherry", "grape"]
    for i, w in enumerate(words):
        tree.insert(i * 37 % 11, w)
    tree.insert(4, "quince")
    print(len(tree), tree.height(), tree.items())
    print(tree.find(4), tree.find(100), 5 in tree, 77 in tree, 77 not in tree)
    found = tree.find(8)
    if found:
        print(found.upper(), len(found))
    numbers = [3, 1, 4, 1, 5, 9, 2, 6]
    print(show(build(numbers)))
    print(show(reverse(build(numbers))))
    print(show(build([])))


if __name__ == "__main__":
    main()

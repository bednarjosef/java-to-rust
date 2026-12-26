class Node:
    def __init__(self, v, left=None, right=None):
        self.v, self.left, self.right = v, left, right
    def __iter__(self):
        if self.left:
            yield from self.left
        yield self.v
        if self.right:
            yield from self.right
t = Node(5, Node(2), Node(8, Node(6)))
print(list(t), sum(t), max(t))
print(" ".join(map(str, t)))

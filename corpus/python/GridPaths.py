"""Ways through a maze: breadth first, and with costs."""
import heapq
from collections import deque
from typing import Optional

MAZE = [
    "S..#....",
    ".#.#.##.",
    ".#...#..",
    ".####.#.",
    "......#E",
]

Place = tuple[int, int]


def find(maze: list[str], what: str) -> Optional[Place]:
    for r, row in enumerate(maze):
        for c, cell in enumerate(row):
            if cell == what:
                return r, c
    return None


def neighbours(maze: list[str], at: Place) -> list[Place]:
    r, c = at
    out = []
    for dr, dc in ((-1, 0), (1, 0), (0, -1), (0, 1)):
        nr, nc = r + dr, c + dc
        if 0 <= nr < len(maze) and 0 <= nc < len(maze[0]) and maze[nr][nc] != "#":
            out.append((nr, nc))
    return out


def shortest(maze: list[str], start: Place, end: Place) -> list[Place]:
    came_from: dict[Place, Place] = {start: start}
    queue = deque([start])
    while queue:
        at = queue.popleft()
        if at == end:
            break
        for n in neighbours(maze, at):
            if n not in came_from:
                came_from[n] = at
                queue.append(n)
    if end not in came_from:
        return []
    path = [end]
    while path[-1] != start:
        path.append(came_from[path[-1]])
    path.reverse()
    return path


def cheapest(costs: list[list[int]]) -> int:
    rows, cols = len(costs), len(costs[0])
    best = [[10 ** 9] * cols for _ in range(rows)]
    best[0][0] = costs[0][0]
    heap = [(costs[0][0], 0, 0)]
    while heap:
        cost, r, c = heapq.heappop(heap)
        if cost > best[r][c]:
            continue
        for nr, nc in ((r + 1, c), (r, c + 1), (r - 1, c), (r, c - 1)):
            if 0 <= nr < rows and 0 <= nc < cols:
                more = cost + costs[nr][nc]
                if more < best[nr][nc]:
                    best[nr][nc] = more
                    heapq.heappush(heap, (more, nr, nc))
    return best[rows - 1][cols - 1]


def main() -> None:
    start, end = find(MAZE, "S"), find(MAZE, "E")
    print(start, end, find(MAZE, "X"))
    if start is None or end is None:
        return
    path = shortest(MAZE, start, end)
    print(len(path), path[:3], path[-1])
    marked = [list(row) for row in MAZE]
    for r, c in path[1:-1]:
        marked[r][c] = "*"
    for row in marked:
        print("".join(row))
    print(cheapest([[1, 3, 1, 2], [1, 5, 1, 1], [4, 2, 1, 9], [1, 1, 1, 1]]))


main()

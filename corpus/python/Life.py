"""Conway's game of life on an endless board: a set of cells."""

Cell = tuple[int, int]

GLIDER = """
.#.
..#
###
"""


def parse(text: str, row: int = 0, column: int = 0) -> set[Cell]:
    cells = set()
    for r, line in enumerate(text.strip().split("\n")):
        for c, mark in enumerate(line):
            if mark == "#":
                cells.add((r + row, c + column))
    return cells


def around(cell: Cell) -> list[Cell]:
    r, c = cell
    return [(r + i, c + j) for i in (-1, 0, 1) for j in (-1, 0, 1) if (i, j) != (0, 0)]


def step(cells: set[Cell]) -> set[Cell]:
    counts: dict[Cell, int] = {}
    for cell in cells:
        for n in around(cell):
            counts[n] = counts.get(n, 0) + 1
    return {cell for cell, n in counts.items() if n == 3 or n == 2 and cell in cells}


def bounds(cells: set[Cell]) -> tuple[int, int, int, int]:
    return min(r for r, _ in cells), max(r for r, _ in cells), min(c for _, c in cells), max(c for _, c in cells)


def draw(cells: set[Cell]) -> str:
    if not cells:
        return "(nothing)"
    top, bottom, left, right = bounds(cells)
    lines = []
    for r in range(top, bottom + 1):
        lines.append("".join("#" if (r, c) in cells else "." for c in range(left, right + 1)))
    return "\n".join(lines)


def main() -> None:
    cells = parse(GLIDER) | parse("###", 0, 10)
    for generation in range(5):
        print(f"generation {generation}: {len(cells)} cells, {bounds(cells)}")
        print(draw(cells))
        cells = step(cells)
    pentomino = parse(".##\n##.\n.#.")
    history = [len(pentomino)]
    for _ in range(100):
        pentomino = step(pentomino)
        history.append(len(pentomino))
    print(history[:20], max(history), history.index(max(history)))
    print(sorted(pentomino)[:4])
    lonely = step({(5, 5)})
    print(lonely == set(), len(lonely), draw(lonely))


main()

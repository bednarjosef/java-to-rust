"""Backtracking: queens, sudoku, permutations, words in a grid."""
from itertools import combinations, permutations, product


def queens(n, placed=()):
    row = len(placed)
    if row == n:
        yield placed
        return
    for col in range(n):
        if all(col != c and abs(col - c) != row - r for r, c in enumerate(placed)):
            yield from queens(n, placed + (col,))


SUDOKU = [
    "53..7....",
    "6..195...",
    ".98....6.",
    "8...6...3",
    "4..8.3..1",
    "7...2...6",
    ".6....28.",
    "...419..5",
    "....8..79",
]


def candidates(board, r, c):
    used = set(board[r]) | {board[i][c] for i in range(9)}
    top, left = r // 3 * 3, c // 3 * 3
    used |= {board[i][j] for i in range(top, top + 3) for j in range(left, left + 3)}
    return [d for d in "123456789" if d not in used]


def solve(board):
    empty = [(r, c) for r in range(9) for c in range(9) if board[r][c] == "."]
    if not empty:
        return True
    r, c = min(empty, key=lambda p: len(candidates(board, *p)))
    for d in candidates(board, r, c):
        board[r][c] = d
        if solve(board):
            return True
    board[r][c] = "."
    return False


def send_more_money():
    for s, e, n, d, m, o, r, y in permutations(range(10), 8):
        if m != 1 or s == 0:
            continue
        send = int(f"{s}{e}{n}{d}")
        more = 1000 * m + 100 * o + 10 * r + e
        money = 10000 * m + 1000 * o + 100 * n + 10 * e + y
        if send + more == money:
            return send, more, money


def find_word(grid, word):
    height, width = len(grid), len(grid[0])
    for r, c in product(range(height), range(width)):
        for dr, dc in [(0, 1), (1, 0), (1, 1), (-1, 1)]:
            end_r, end_c = r + dr * (len(word) - 1), c + dc * (len(word) - 1)
            if not (0 <= end_r < height and 0 <= end_c < width):
                continue
            if all(grid[r + dr * i][c + dc * i] == ch for i, ch in enumerate(word)):
                return (r, c), (end_r, end_c)
    return None


if __name__ == "__main__":
    solutions = list(queens(6))
    print(len(solutions), solutions[0])
    for row in range(6):
        print(" ".join("Q" if solutions[0][row] == col else "." for col in range(6)))
    print(sum(1 for _ in queens(8)))
    board = [list(line) for line in SUDOKU]
    if solve(board):
        for row in board:
            print("".join(row))
    print("%d + %d = %d" % send_more_money())
    grid = ["cable", "axyza", "tqwer", "sdogs"]
    for word in ("cat", "dog", "zoo", "able"):
        where = find_word(grid, word)
        print(word, "is at" if where else "is nowhere", where or "")
    pairs = [(a, b) for a, b in combinations([1, 2, 3, 4, 5, 6], 2) if a + b == 7]
    print(pairs)

def cells(size):
    board = [[(r * c) % 3 for c in range(size)] for r in range(size)]
    empty = [(r, c) for r in range(size) for c in range(size) if board[r][c] == 0]
    board[1][1] = 9
    return empty, board

def fill(board, mark):
    free = [(r, c) for r in range(len(board)) for c in range(len(board[r])) if board[r][c] == 0]
    for r, c in free:
        board[r][c] = mark
    return len(free)

empty, board = cells(4)
print(empty, fill(board, 7), board)
names = {"sum": lambda a, b: a + b, "dif": lambda a, b: a - b}
print([f(5, 3) for f in names.values()], names["sum"](1, 2))
x, y = {1, 2}, {1, 2, 3}
print(x < y, x < x, y >= x, y > x)

"""Matrices of floats: products, determinants and systems of equations."""
import math


class Singular(Exception):
    pass


class Matrix:
    def __init__(self, rows: list[list[float]]) -> None:
        self.rows = rows
        self.height = len(rows)
        self.width = len(rows[0])

    @staticmethod
    def identity(n: int) -> "Matrix":
        return Matrix([[1.0 if i == j else 0.0 for j in range(n)] for i in range(n)])

    def __mul__(self, other: "Matrix") -> "Matrix":
        if self.width != other.height:
            raise ValueError(f"{self.height}x{self.width} by {other.height}x{other.width}")
        rows = [[0.0] * other.width for _ in range(self.height)]
        for i in range(self.height):
            for j in range(other.width):
                total = 0.0
                for k in range(self.width):
                    total += self.rows[i][k] * other.rows[k][j]
                rows[i][j] = total
        return Matrix(rows)

    def __eq__(self, other: object) -> bool:
        return isinstance(other, Matrix) and self.rows == other.rows

    def transposed(self) -> "Matrix":
        return Matrix([[self.rows[i][j] for i in range(self.height)] for j in range(self.width)])

    def determinant(self) -> float:
        rows = [row[:] for row in self.rows]
        sign = 1.0
        n = self.height
        for i in range(n):
            pivot = max(range(i, n), key=lambda r: abs(rows[r][i]))
            if rows[pivot][i] == 0:
                return 0.0
            if pivot != i:
                rows[i], rows[pivot] = rows[pivot], rows[i]
                sign = -sign
            for r in range(i + 1, n):
                factor = rows[r][i] / rows[i][i]
                for c in range(i, n):
                    rows[r][c] -= factor * rows[i][c]
        product = sign
        for i in range(n):
            product *= rows[i][i]
        return product

    def show(self) -> str:
        return "\n".join(" ".join(f"{x:8.3f}" for x in row) for row in self.rows)


def solve(a: Matrix, b: list[float]) -> list[float]:
    n = a.height
    rows = [a.rows[i] + [b[i]] for i in range(n)]
    for i in range(n):
        pivot = max(range(i, n), key=lambda r: abs(rows[r][i]))
        if abs(rows[pivot][i]) < 1e-12:
            raise Singular("no single solution")
        rows[i], rows[pivot] = rows[pivot], rows[i]
        for r in range(n):
            if r != i:
                factor = rows[r][i] / rows[i][i]
                rows[r] = [x - factor * y for x, y in zip(rows[r], rows[i])]
    return [rows[i][n] / rows[i][i] for i in range(n)]


def main() -> None:
    a = Matrix([[2.0, 1.0, -1.0], [-3.0, -1.0, 2.0], [-2.0, 1.0, 2.0]])
    print(a.show())
    print((a * a).show())
    print(a.transposed().rows)
    print(a * Matrix.identity(3) == a, a.determinant())
    print([round(x, 6) for x in solve(a, [8.0, -11.0, -3.0])])
    try:
        solve(Matrix([[1.0, 2.0], [2.0, 4.0]]), [1.0, 2.0])
    except Singular as e:
        print("singular:", e)
    try:
        a * Matrix([[1.0, 2.0]])
    except ValueError as e:
        print("cannot multiply", e)
    turn = Matrix([[math.cos(0.1), -math.sin(0.1)], [math.sin(0.1), math.cos(0.1)]])
    whole = Matrix.identity(2)
    for _ in range(10):
        whole = whole * turn
    print(f"{math.degrees(math.acos(whole.rows[0][0])):.6f}")
    print(1e16, 1e-5, 123456789.125, 0.1 + 0.2, 1 / 3, -0.0, 5e300 * 1e10, 2.0 ** 0.5, 7 // 2.0, -7.5 % 2)


main()

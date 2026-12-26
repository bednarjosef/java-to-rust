"""Vectors, matrices and polynomials with operators."""
import math


class Vector:
    def __init__(self, *parts):
        self.parts = list(parts)

    def __len__(self):
        return len(self.parts)

    def __getitem__(self, i):
        return self.parts[i]

    def __iter__(self):
        return iter(self.parts)

    def __add__(self, other):
        return Vector(*[a + b for a, b in zip(self, other)])

    def __sub__(self, other):
        return Vector(*(a - b for a, b in zip(self, other)))

    def __mul__(self, k):
        return Vector(*[x * k for x in self.parts])

    def dot(self, other):
        return sum(a * b for a, b in zip(self.parts, other.parts))

    def length(self):
        return math.sqrt(self.dot(self))

    def __eq__(self, other):
        return self.parts == other.parts

    def __repr__(self):
        return "Vector(" + ", ".join(str(p) for p in self.parts) + ")"


class Matrix:
    def __init__(self, rows):
        self.rows = rows
        self.height = len(rows)
        self.width = len(rows[0])

    @classmethod
    def identity(cls, n):
        return cls([[1 if i == j else 0 for j in range(n)] for i in range(n)])

    def transpose(self):
        return Matrix([list(col) for col in zip(*self.rows)])

    def __matmul__(self, other):
        if self.width != other.height:
            raise ValueError(f"cannot multiply {self.height}x{self.width} by {other.height}x{other.width}")
        cols = other.transpose().rows
        return Matrix([[sum(a * b for a, b in zip(row, col)) for col in cols] for row in self.rows])

    def __pow__(self, n):
        result = Matrix.identity(self.height)
        base = self
        while n > 0:
            if n % 2:
                result = result @ base
            base = base @ base
            n //= 2
        return result

    def __str__(self):
        return "\n".join(" ".join(f"{x:4d}" for x in row) for row in self.rows)


class Polynomial:
    """Coefficients from the lowest power up."""

    def __init__(self, coefficients):
        while coefficients and coefficients[-1] == 0:
            coefficients = coefficients[:-1]
        self.coefficients = coefficients

    def __call__(self, x):
        result = 0
        for c in reversed(self.coefficients):
            result = result * x + c
        return result

    def __mul__(self, other):
        out = [0] * (len(self.coefficients) + len(other.coefficients) - 1)
        for i, a in enumerate(self.coefficients):
            for j, b in enumerate(other.coefficients):
                out[i + j] += a * b
        return Polynomial(out)

    def derivative(self):
        return Polynomial([i * c for i, c in enumerate(self.coefficients)][1:])

    def __str__(self):
        terms = []
        for power, c in enumerate(self.coefficients):
            if c == 0:
                continue
            if power == 0:
                terms.append(str(c))
            elif power == 1:
                terms.append(f"{c}x")
            else:
                terms.append(f"{c}x^{power}")
        return " + ".join(reversed(terms)) or "0"


def main():
    a = Vector(1.0, 2.0, 2.0)
    b = Vector(0.5, -1.0, 4.0)
    print(a + b, a - b, a * 2.0)
    print(a.dot(b), a.length(), len(a), a[-1])
    print(a == Vector(1.0, 2.0, 2.0), a == b)
    print([x for x in a if x > 1])
    fib = Matrix([[1, 1], [1, 0]])
    print(fib ** 10)
    try:
        fib @ Matrix([[1, 2, 3]])
    except ValueError as e:
        print("error:", e)
    print(Matrix([[1, 2, 3], [4, 5, 6]]).transpose().rows)
    p = Polynomial([1, -3, 0, 2])
    print(p, "|", p.derivative(), "|", p * p, "|", p(3))


if __name__ == "__main__":
    main()

"""Numbers of any size: factorials, Fibonacci, a toy RSA, digits."""


def factorial(n):
    result = 1
    for i in range(2, n + 1):
        result *= i
    return result


def fibonacci(n):
    a, b = 0, 1
    for _ in range(n):
        a, b = b, a + b
    return a


def digit_sum(n):
    return sum(int(d) for d in str(n))


def extended_gcd(a, b):
    if b == 0:
        return a, 1, 0
    g, x, y = extended_gcd(b, a % b)
    return g, y, x - (a // b) * y


def inverse(a, m):
    g, x, _ = extended_gcd(a, m)
    if g != 1:
        raise ValueError(f"{a} has no inverse modulo {m}")
    return x % m


def is_prime(n):
    if n < 2:
        return False
    for p in (2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37):
        if n % p == 0:
            return n == p
    d, s = n - 1, 0
    while d % 2 == 0:
        d //= 2
        s += 1
    for a in (2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37):
        x = pow(a, d, n)
        if x in (1, n - 1):
            continue
        for _ in range(s - 1):
            x = x * x % n
            if x == n - 1:
                break
        else:
            return False
    return True


def next_prime(n):
    n += 1
    while not is_prime(n):
        n += 1
    return n


def isqrt(n):
    x = n
    y = (x + 1) // 2
    while y < x:
        x = y
        y = (x + n // x) // 2
    return x


def main():
    print(factorial(30))
    print(fibonacci(150))
    print(digit_sum(2 ** 1000), digit_sum(factorial(100)))
    p = next_prime(10 ** 18)
    q = next_prime(p)
    n = p * q
    phi = (p - 1) * (q - 1)
    e = 65537
    d = inverse(e, phi)
    message = int.from_bytes("Hello, RSA!".encode(), "big")
    cipher = pow(message, e, n)
    plain = pow(cipher, d, n)
    print(p, q)
    print(cipher)
    print(plain == message, plain.to_bytes(11, "big").decode())
    print(isqrt(2 * 10 ** 60))
    print(len(str(3 ** 500)), hex(2 ** 70), -7 // 2, -7 % 3, 7 // -2)
    try:
        inverse(6, 9)
    except ValueError as error:
        print(error)


if __name__ == "__main__":
    main()

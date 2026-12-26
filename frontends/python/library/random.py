"""Python's `random`: the Mersenne Twister, so that a seed gives the same numbers as in Python."""
import math
import time


class Random:
    def __init__(self, seed=None):
        self.words = [0] * 624
        self.at = 624
        self.other = None
        self.seed(seed)

    def seed(self, n=None):
        if n is None:
            n = time.time_ns()
        n = abs(n)
        key = [n & 0xFFFFFFFF]
        while n >> 32 > 0:
            n >>= 32
            key.append(n & 0xFFFFFFFF)
        self.fill(19650218)
        words = self.words
        i, j = 1, 0
        for _ in range(624):
            words[i] = ((words[i] ^ ((words[i - 1] ^ (words[i - 1] >> 30)) * 1664525)) + key[j] + j) & 0xFFFFFFFF
            i += 1
            j = (j + 1) % len(key)
            if i == 624:
                words[0] = words[623]
                i = 1
        for _ in range(623):
            words[i] = ((words[i] ^ ((words[i - 1] ^ (words[i - 1] >> 30)) * 1566083941)) - i) & 0xFFFFFFFF
            i += 1
            if i == 624:
                words[0] = words[623]
                i = 1
        words[0] = 0x80000000
        self.other = None

    def fill(self, n):
        self.words[0] = n
        for i in range(1, 624):
            before = self.words[i - 1]
            self.words[i] = (1812433253 * (before ^ (before >> 30)) + i) & 0xFFFFFFFF
        self.at = 624

    def word(self):
        """The next 32 bits."""
        if self.at == 624:
            words = self.words
            for i in range(624):
                y = (words[i] & 0x80000000) | (words[(i + 1) % 624] & 0x7FFFFFFF)
                words[i] = words[(i + 397) % 624] ^ (y >> 1) ^ (0x9908B0DF if y % 2 == 1 else 0)
            self.at = 0
        y = self.words[self.at]
        self.at += 1
        y ^= y >> 11
        y ^= (y << 7) & 0x9D2C5680
        y ^= (y << 15) & 0xEFC60000
        return y ^ (y >> 18)

    def random(self):
        high = self.word() >> 5
        low = self.word() >> 6
        return (high * 67108864 + low) / 9007199254740992

    def getrandbits(self, k):
        if k <= 32:
            return self.word() >> (32 - k)
        low = self.word()
        return (self.word() >> (64 - k)) << 32 | low

    def below(self, n):
        """A number from 0 to `n`, without `n`."""
        k = n.bit_length()
        r = self.getrandbits(k)
        while r >= n:
            r = self.getrandbits(k)
        return r

    def randrange(self, start, stop=None, step=1):
        if stop is None:
            start, stop = 0, start
        count = (stop - start + step - 1) // step if step > 0 else (stop - start + step + 1) // step
        if count <= 0:
            raise ValueError("empty range for randrange()")
        return start + step * self.below(count)

    def randint(self, a, b):
        if b < a:
            raise ValueError("empty range for randint()")
        return a + self.below(b - a + 1)

    def choice(self, items):
        if not items:
            raise IndexError("Cannot choose from an empty sequence")
        return items[self.below(len(items))]

    def shuffle(self, items):
        for i in reversed(range(1, len(items))):
            j = self.below(i + 1)
            items[i], items[j] = items[j], items[i]

    def sample(self, items, k):
        n = len(items)
        if k < 0 or k > n:
            raise ValueError("Sample larger than population or is negative")
        out = []
        size = 21
        if k > 5:
            size += 4 ** math.ceil(math.log(k * 3, 4))
        if n <= size:
            pool = list(items)
            for i in range(k):
                j = self.below(n - i)
                out.append(pool[j])
                pool[j] = pool[n - i - 1]
        else:
            chosen = set()
            for _ in range(k):
                j = self.below(n)
                while j in chosen:
                    j = self.below(n)
                chosen.add(j)
                out.append(items[j])
        return out

    def choices(self, items, weights=None, k=1):
        if weights is None:
            return [items[int(self.random() * len(items))] for _ in range(k)]
        sums = []
        total = 0.0
        for w in weights:
            total += w
            sums.append(total)
        out = []
        for _ in range(k):
            x = self.random() * total
            i = 0
            while i < len(sums) - 1 and sums[i] <= x:
                i += 1
            out.append(items[i])
        return out

    def uniform(self, a, b):
        return a + (b - a) * self.random()

    def gauss(self, mu=0.0, sigma=1.0):
        z = self.other
        self.other = None
        if z is None:
            x = self.random() * math.tau
            g = math.sqrt(-2.0 * math.log(1.0 - self.random()))
            z = math.cos(x) * g
            self.other = math.sin(x) * g
        return mu + z * sigma

    def normalvariate(self, mu=0.0, sigma=1.0):
        while True:
            u = self.random()
            v = 1.0 - self.random()
            z = 4 * math.exp(-0.5) / math.sqrt(2.0) * (u - 0.5) / v
            if z * z / 4.0 <= -math.log(v):
                return mu + z * sigma

    def expovariate(self, rate=1.0):
        return -math.log(1.0 - self.random()) / rate


rng = Random()


def seed(n=None):
    rng.seed(n)


def random():
    return rng.random()


def getrandbits(k):
    return rng.getrandbits(k)


def randrange(start, stop=None, step=1):
    return rng.randrange(start, stop, step)


def randint(a, b):
    return rng.randint(a, b)


def choice(items):
    return rng.choice(items)


def shuffle(items):
    rng.shuffle(items)


def sample(items, k):
    return rng.sample(items, k)


def choices(items, weights=None, k=1):
    return rng.choices(items, weights, k)


def uniform(a, b):
    return rng.uniform(a, b)


def gauss(mu=0.0, sigma=1.0):
    return rng.gauss(mu, sigma)


def normalvariate(mu=0.0, sigma=1.0):
    return rng.normalvariate(mu, sigma)


def expovariate(rate=1.0):
    return rng.expovariate(rate)

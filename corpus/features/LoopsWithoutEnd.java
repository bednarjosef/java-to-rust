/** Loops that count and have no bound: only what is in them ends them. */
public class LoopsWithoutEnd {
    static int nextPrime(int after) {
        int found = 0;
        next:
        for (int n = after + 1; ; n++) {
            for (int d = 2; d * d <= n; d++) {
                if (n % d == 0) {
                    continue next;
                }
            }
            found = n;
            break;
        }
        return found;
    }

    static int length(int[] values) {
        int sum = 0;
        for (int i = 0; ; i++) {
            if (values[i] < 0) {
                break;
            }
            sum += values[i] * i;
        }
        return sum;
    }

    /** Never comes to an end by itself, so nothing is behind it. */
    static int root(int of) {
        for (int i = 1; ; i++) {
            if (i * i >= of) {
                return i;
            }
        }
    }

    /** Only a `return` or an exception ends it. */
    static String fits(int least, int most, int size) {
        for (int n = least; ; n++) {
            if (n * n >= size) {
                return "size " + n;
            }
            if (n >= most) {
                throw new IllegalArgumentException(size + " is too much for " + n);
            }
        }
    }

    static long powerAbove(long least) {
        long power = 1;
        for (long exponent = 1; ; exponent += 2) {
            power *= 4;
            if (power > least) {
                return power * exponent;
            }
            if (exponent > 60) {
                break;
            }
        }
        return -1;
    }

    static String kind(int n) {
        StringBuilder text = new StringBuilder();
        text.append(n > 9 ? n : "few").append(n % 2 == 0 ? '!' : "");
        return text + " " + (n == 3 ? "three" : n);
    }

    public static void main(String[] args) {
        System.out.println(nextPrime(1) + " " + nextPrime(89) + " " + nextPrime(113));
        System.out.println(length(new int[] {4, 5, 6, -1, 8}));
        System.out.println(root(50) + " " + root(1));
        System.out.println(fits(2, 9, 30));
        try {
            System.out.println(fits(1, 4, 30));
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(powerAbove(1000) + " " + powerAbove(3));
        System.out.println(kind(3) + ", " + kind(12) + ", " + kind(4));
    }
}

/** Values that locals are given, and that nothing reads before they are given the next one. */
public class GivenForNothing {
    static int sign(int n) {
        int sign = 0;
        if (n > 0) {
            sign = 1;
        } else if (n < 0) {
            sign = -1;
        } else {
            sign = 0;
        }
        return sign;
    }

    static int find(int[] numbers, int number) {
        int at = -1;
        int seen = 0;
        for (int i = 0; i < numbers.length; i++) {
            seen++;
            if (numbers[i] == number) {
                at = i;
                seen = 100;
                return at + seen;
            }
        }
        at = seen;
        seen = 0;
        return at;
    }

    static String name(int n) {
        String name = "";
        switch (n) {
            case 1:
                name = "one";
                break;
            case 2:
                name = "two";
                break;
            default:
                name = "many";
        }
        String last = name;
        name = null;
        return last;
    }

    /** The first value of `next` is not read, that of `by` is. */
    static int steps(int n) {
        int next = 5;
        int by = 1;
        while (true) {
            next = n - by;
            if (next < 3) {
                break;
            }
            by = next;
            n--;
        }
        by = n;
        return next + n;
    }

    /** Whether a value is read depends on how often the loop runs, and where it goes on. */
    static String rounds(int n) {
        int before = 7;
        int sum = 0;
        int after = 0;
        for (int i = 0; i < n; i++) {
            if (i % 3 == 1) {
                before = i;
                continue;
            }
            sum += before;
            before = i * 10;
            after = sum;
            if (sum > 60) {
                after = -1;
                break;
            }
            after++;
        }
        return before + " " + sum + " " + after;
    }

    static int caught(String text) {
        int length = -1;
        try {
            length = 0;
            length = Integer.parseInt(text);
            length = length * 2;
        } catch (NumberFormatException e) {
            return length;
        }
        return length;
    }

    public static void main(String[] args) {
        System.out.println(sign(4) + " " + sign(-4) + " " + sign(0));
        int[] numbers = {1, 2, 3};
        System.out.println(find(numbers, 3) + " " + find(numbers, 5));
        System.out.println(name(1) + name(2) + name(3) + steps(20));
        System.out.println(rounds(0) + ", " + rounds(4) + ", " + rounds(12));
        System.out.println(caught("21") + " " + caught("no number"));
    }
}

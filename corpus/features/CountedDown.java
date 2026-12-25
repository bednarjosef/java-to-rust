/** Loops whose test takes the step: `while (n-- > 0)` and its like. */
public class CountedDown {
    static String repeated(String text, int times) {
        StringBuilder out = new StringBuilder();
        while (times-- > 0) {
            out.append(text);
        }
        return out.toString();
    }

    static int lastOf(int[] values, int wanted) {
        for (int i = values.length; i-- > 0; ) {
            if (values[i] == wanted) {
                return i;
            }
        }
        return -1;
    }

    static int sumBelow(int n) {
        int sum = 0;
        while (--n >= 0) {
            if (n % 3 == 0) {
                continue;
            }
            sum += n;
        }
        return sum;
    }

    static int leftOver(int n, int most) {
        int sum = 0;
        while (n-- > 0) {
            sum += n;
            if (sum > most) {
                break;
            }
        }
        return sum * 1000 + n;
    }

    static String upwards(int from, int to) {
        String out = "";
        while (from++ < to) {
            if (from % 2 == 0) {
                from++;
            }
            out += from + " ";
        }
        return out + from;
    }

    public static void main(String[] args) {
        System.out.println(repeated("ab", 3) + repeated("x", 0) + repeated("y", -2));
        int[] values = {4, 7, 4, 9};
        System.out.println(lastOf(values, 4) + " " + lastOf(values, 5) + " " + sumBelow(10) + " " + sumBelow(-1));
        System.out.println(leftOver(10, 20) + " " + leftOver(3, 20));
        System.out.println(upwards(1, 9) + " " + upwards(5, 5));
        int rounds = 3;
        while (rounds-- > 0) {
            System.out.println("round " + rounds);
        }
        int k = 2;
        while (k-- != 0) {
            System.out.print(k + " ");
        }
        System.out.println(k);
    }
}

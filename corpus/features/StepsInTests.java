/** Places that move on within a test, and numbers near the ends of their types. */
public class StepsInTests {
    static boolean mirrored(String text) {
        int from = 0;
        int to = text.length() - 1;
        while (from < to) {
            if (text.charAt(from++) != text.charAt(to--)) {
                return false;
            }
        }
        return true;
    }

    static int common(int[] a, int[] b) {
        int i = 0;
        int j = 0;
        while (i < a.length && j < b.length) {
            if (a[i++] != b[j++]) return i - 1;
        }
        return i;
    }

    static int even(int n) {
        return n & -2;
    }

    static int half(int size) {
        int at = (size - 1) & -4;
        int[] places = new int[size];
        places[at] = size;
        return places[at] + at;
    }

    static int mixed(int x) {
        return Integer.rotateLeft(x, 7) ^ Integer.rotateRight(x, 3);
    }

    static int wrapped(int by) {
        return Integer.MAX_VALUE + by;
    }

    static String named(int n) {
        if (n < 0) return "below";
        return n > 9 ? "large" : n == 0 ? "none" : "small";
    }

    public static void main(String[] args) {
        System.out.println(mirrored("racecar") + " " + mirrored("abca") + " " + mirrored(""));
        System.out.println(common(new int[] {1, 2, 3}, new int[] {1, 2, 4, 5}) + " " + common(new int[] {7}, new int[] {7, 8}));
        System.out.println(even(7) + " " + even(-7) + " " + half(11) + " " + mixed(12345));
        System.out.println(wrapped(args.length) + " " + wrapped(args.length + 2));
        System.out.println(named(-1) + named(0) + named(5) + named(10));
    }
}

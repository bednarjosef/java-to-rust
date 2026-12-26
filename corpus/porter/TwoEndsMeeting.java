/** Two positions that walk towards each other, over arrays and texts that can be empty. */
public class TwoEndsMeeting {
    static boolean reads(String s) {
        int i = 0;
        int j = s.length() - 1;
        while (i < j) {
            if (s.charAt(i) == ' ') {
                i++;
            } else if (s.charAt(j) == ' ') {
                j--;
            } else {
                if (s.charAt(i) != s.charAt(j)) {
                    return false;
                }
                i++;
                j--;
            }
        }
        return true;
    }

    static String pair(int[] sorted, int sum) {
        int left = 0;
        int right = sorted.length - 1;
        while (left < right) {
            int now = sorted[left] + sorted[right];
            if (now == sum) {
                return sorted[left] + "+" + sorted[right];
            }
            if (now < sum) {
                left++;
            } else {
                right--;
            }
        }
        return "none";
    }

    static void turn(int[] a) {
        for (int i = 0, j = a.length - 1; i < j; i++, j--) {
            int kept = a[i];
            a[i] = a[j];
            a[j] = kept;
        }
    }

    /** Where it stops is seen here: of nothing, one before the first. */
    static int lastEven(int[] a) {
        int at = a.length - 1;
        while (0 < at && a[at] % 2 != 0) {
            at--;
        }
        return at;
    }

    /** With itself, too: of an empty array there is no middle. */
    static int middles(int[] a) {
        int low = 0;
        int high = a.length - 1;
        int seen = 0;
        while (low <= high) {
            seen += a[(low + high) / 2];
            low++;
            high--;
        }
        return seen;
    }

    static int rain(int[] walls) {
        int left = 0;
        int right = walls.length - 1;
        int most = 0;
        int water = 0;
        while (left < right) {
            int lower = walls[left] < walls[right] ? walls[left++] : walls[right--];
            most = Math.max(most, lower);
            water += most - lower;
        }
        return water;
    }

    static int between(int[] a, int from, int to) {
        if (from >= to) {
            return 0;
        }
        return a[to] - a[from] + between(a, from + 1, to - 2);
    }

    static String show(int[] a) {
        StringBuilder out = new StringBuilder("[");
        for (int x : a) {
            out.append(' ').append(x);
        }
        return out.append(" ]").toString();
    }

    public static void main(String[] args) {
        for (String s : new String[] {"", "a", "ab", "never odd or even", "  ", "a b", " a  "}) {
            System.out.println("'" + s + "' " + reads(s));
        }
        int[][] all = {{}, {4}, {1, 3}, {1, 2, 4, 7, 11, 15}, {2, 2, 2}, {5, 3, 1}};
        for (int[] a : all) {
            System.out.println(show(a) + " " + pair(a, 4) + " " + pair(a, 15) + " " + pair(a, 100));
            System.out.println("  " + lastEven(a) + " " + middles(a) + " " + between(a, 0, a.length - 1));
            turn(a);
            System.out.println("  " + show(a));
        }
        System.out.println(rain(new int[0]) + " " + rain(new int[] {3}));
        System.out.println(rain(new int[] {0, 1, 0, 2, 1, 0, 1, 3, 2, 1, 2, 1}));
    }
}

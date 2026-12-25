import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Random;

/** Arrays and lists that loops fill right after they are made. */
public class FilledWhereTheyAreMade {
    /** Sets that grow together; each has a parent. */
    static class Sets {
        private final int[] parent;
        private final int[] size;
        private final long[] squares;
        private final List<String> names;

        Sets(int n) {
            parent = new int[n];
            size = new int[n];
            for (int i = 0; i < n; i++) {
                parent[i] = i;
                size[i] = 1;
            }
            squares = new long[parent.length];
            for (int i = 0; i < parent.length; i++) {
                squares[i] = (long) i * i;
            }
            names = new ArrayList<>();
            for (int i = 0; i < n; i++) {
                names.add("n" + i);
            }
        }

        int find(int i) {
            while (parent[i] != i) {
                i = parent[i];
            }
            return i;
        }

        void join(int a, int b) {
            int from = find(a);
            int to = find(b);
            if (from != to) {
                parent[from] = to;
                size[to] += size[from];
            }
        }
    }

    static int[][] table(int rows, int columns) {
        int[][] table = new int[rows][columns];
        for (int i = 0; i < rows; i++) {
            for (int j = 0; j < columns; j++) {
                table[i][j] = i * j;
            }
        }
        return table;
    }

    static char[] reversed(String text) {
        char[] letters = new char[text.length()];
        for (int i = 0; i < text.length(); i++) {
            letters[i] = text.charAt(text.length() - 1 - i);
        }
        return letters;
    }

    static boolean[] flags(int[] numbers, int k) {
        boolean[] flags = new boolean[numbers.length + 1];
        for (int i = 0; i <= numbers.length; i++) {
            flags[i] = i % k == 0;
        }
        for (int i = 0; i < numbers.length; i++) {
            if (numbers[i] > k) {
                flags[i] = true;
            }
        }
        return flags;
    }

    /** Each number needs the ones before it. */
    static long[] sums(int[] numbers) {
        long[] sums = new long[numbers.length + 1];
        for (int i = 0; i < numbers.length; i++) {
            sums[i + 1] = sums[i] + numbers[i];
        }
        return sums;
    }

    /** What could be made of a negative number of rows is not. */
    static String room(int n) {
        try {
            int[] some = new int[n];
            for (int i = 0; i < n; i++) {
                some[i] = 2 * i;
            }
            return Arrays.toString(some);
        } catch (NegativeArraySizeException e) {
            return "no room for " + n;
        }
    }

    static List<Integer> squares(int n) {
        List<Integer> squares = new ArrayList<>(n);
        for (int i = 1; i <= n; i++) {
            squares.add(i * i);
        }
        return squares;
    }

    public static void main(String[] args) {
        Sets sets = new Sets(6);
        sets.join(0, 2);
        sets.join(2, 5);
        System.out.println(sets.find(0) + " " + sets.size[5] + " " + sets.squares[4] + " " + sets.names);
        System.out.println(Arrays.deepToString(table(3, 4)));
        System.out.println(new String(reversed("abc")) + " " + Arrays.toString(flags(new int[] {1, 5, 2}, 2)));
        System.out.println(Arrays.toString(sums(new int[] {4, 5, 6})) + " " + squares(4));
        System.out.println(room(3) + " " + room(-3));
        Random random = new Random(7);
        double[] some = new double[args.length + 3];
        for (int i = 0; i < some.length; i++) {
            some[i] = random.nextInt(10);
        }
        System.out.println(Arrays.toString(some));
    }
}

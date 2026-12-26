import java.util.Arrays;

/** Arrays that static fields hold, worked out as the program starts, shown whole and asked for parts. */
public class LateStaticsShown {
    static final int SIZE = Integer.parseInt("4");
    static final int[] SQUARES = squares(SIZE);
    static final boolean[] FLAGS = new boolean[SIZE];
    static final String[] NAMES = "a,b,c".split(",");
    static final long[] ZEROS = new long[3];
    static final double[] HALVES = {0.5, 1, 1.5};
    static final int[][] TABLE = new int[2][3];

    static int[] squares(int n) {
        int[] out = new int[n];
        for (int i = 0; i < n; i++) {
            out[i] = i * i;
        }
        return out;
    }

    public static void main(String[] args) {
        System.out.println(Arrays.toString(SQUARES) + " " + Arrays.toString(FLAGS).toUpperCase());
        System.out.println(Arrays.toString(NAMES) + Arrays.toString(ZEROS) + Arrays.toString(HALVES));
        System.out.println(Arrays.deepToString(TABLE));
        System.out.println(ZEROS.length + ZEROS[1] + SIZE);
        System.out.println(Arrays.stream(SQUARES).sum() + " " + Arrays.asList(NAMES) + String.join("-", NAMES));
    }
}

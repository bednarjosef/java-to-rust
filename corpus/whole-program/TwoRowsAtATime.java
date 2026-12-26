import java.util.Arrays;

/** Names two rows of one table at a time, and changes one of them by the other. */
public class TwoRowsAtATime {
    private final double[][] rows;
    private final int size;

    TwoRowsAtATime(double[][] of) {
        size = of.length;
        rows = new double[size][size];
        for (int j = 0; j < size; j++) {
            double[] row = rows[j];
            double sum = 0;
            for (int k = 0; k < j; k++) {
                double[] other = rows[k];
                double s = 0;
                for (int i = 0; i < k; i++) {
                    s += other[i] * row[i];
                }
                row[k] = s = (of[j][k] - s) / rows[k][k];
                sum += s * s;
            }
            rows[j][j] = Math.sqrt(Math.max(of[j][j] - sum, 0));
        }
    }

    double[] solve(double[] b) {
        double[] x = b.clone();
        for (int k = 0; k < size; k++) {
            for (int i = 0; i < k; i++) {
                x[k] -= x[i] * rows[k][i];
            }
            x[k] /= rows[k][k];
        }
        for (int k = size - 1; k >= 0; k--) {
            for (int i = k + 1; i < size; i++) {
                x[k] -= x[i] * rows[i][k];
            }
            x[k] /= rows[k][k];
        }
        return x;
    }

    /** Takes the first row from the others until their first numbers are 0, the largest one first. */
    static int steps(int[][] table) {
        int steps = 0;
        for (int at = 0; at + 1 < table.length; at++) {
            int best = at;
            for (int i = at + 1; i < table.length; i++) {
                if (Math.abs(table[i][at]) > Math.abs(table[best][at])) {
                    best = i;
                }
            }
            int[] row = table[at];
            table[at] = table[best];
            table[best] = row;
            int[] first = table[at];
            for (int i = at + 1; i < table.length; i++) {
                int[] next = table[i];
                while (next[at] != 0 && first[at] != 0) {
                    int times = next[at] / first[at];
                    for (int j = 0; j < next.length; j++) {
                        next[j] -= times * first[j];
                    }
                    steps++;
                    if (Math.abs(next[at]) < Math.abs(first[at]) && next[at] != 0) {
                        for (int j = 0; j < next.length; j++) {
                            int old = first[j];
                            first[j] = next[j];
                            next[j] = old;
                        }
                    }
                }
            }
        }
        return steps;
    }

    public static void main(String[] args) {
        TwoRowsAtATime half = new TwoRowsAtATime(new double[][] {{4, 2, 2}, {2, 5, 3}, {2, 3, 6}});
        for (double[] row : half.rows) {
            System.out.println(String.format("%.3f %.3f %.3f", row[0], row[1], row[2]));
        }
        double[] x = half.solve(new double[] {8, 10, 11});
        System.out.println(String.format("%.3f %.3f %.3f", x[0], x[1], x[2]));
        int[][] table = {{2, 4, 6}, {3, 5, 9}, {7, 1, 8}};
        System.out.println(steps(table) + " " + Arrays.deepToString(table));
    }
}

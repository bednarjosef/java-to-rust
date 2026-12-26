import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Tables that are put together row by row, beside others of their kind that have rows in common. */
public class TablesSideBySide {
    static double[][] roads(double[][] lengths) {
        List<double[]> roads = new ArrayList<>();
        for (int from = 0; from < lengths.length; from++) {
            for (int to = 0; to < lengths.length; to++) {
                if (lengths[from][to] > 0) {
                    roads.add(new double[] {from, to, lengths[from][to]});
                }
            }
        }
        return roads.toArray(new double[0][]);
    }

    /** The table that this makes has the rows of the other. */
    static double total(double[][] roads, int more) {
        double[][] all = Arrays.copyOf(roads, roads.length + more);
        for (int i = 0; i < more; i++) {
            all[roads.length + i] = new double[] {i, i, 0.5};
        }
        double total = 0;
        for (double[] road : all) {
            total += road[2];
        }
        return total;
    }

    static double[][] withTolls(double[][] lengths, double[] tolls) {
        int n = lengths.length;
        double[][] paid = new double[n][n];
        for (int i = 0; i < n; i++) {
            for (int j = 0; j < n; j++) {
                if (lengths[i][j] > 0) {
                    paid[i][j] = lengths[i][j] + tolls[j];
                }
            }
        }
        return paid;
    }

    static double[][] nearest(double[][] lengths) {
        double[][] result = new double[lengths.length][];
        for (int i = 0; i < lengths.length; i++) {
            result[i] = new double[] {-1, Double.MAX_VALUE};
            for (int j = 0; j < lengths.length; j++) {
                if (lengths[i][j] > 0 && lengths[i][j] < result[i][1]) {
                    result[i][0] = j;
                    result[i][1] = lengths[i][j];
                }
            }
        }
        return result;
    }

    static void show(String what, double[][] table) {
        System.out.println(what + ": " + table.length + " rows");
        for (double[] row : table) {
            System.out.println("  " + Arrays.toString(row));
        }
    }

    public static void main(String[] args) {
        double[][] lengths = {{0, 3.5, 7.25}, {3.5, 0, 0}, {7.25, 1.5, 0}};
        double[][] roads = roads(lengths);
        show("roads", roads);
        System.out.println("in all " + total(roads, 3));
        double[][] paid = withTolls(lengths, new double[] {0.5, 1.5, 2.5});
        show("with tolls", paid);
        show("nearest", nearest(paid));
        System.out.println("and with tolls " + total(roads(paid), 1));
    }
}

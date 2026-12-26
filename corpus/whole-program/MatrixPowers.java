import java.util.*;
/** Matrices that a method fills before it gives them away, multiplied and copied. */
public class MatrixPowers {
    static class Matrix {
        private final double[][] cells;
        Matrix(int n, int m) { cells = new double[n][m]; }
        static Matrix identity(int n) {
            Matrix r = new Matrix(n, n);
            for (int i = 0; i < n; i++) r.cells[i][i] = 1;
            return r;
        }
        Matrix times(Matrix o) {
            Matrix r = new Matrix(cells.length, o.cells[0].length);
            for (int i = 0; i < cells.length; i++)
                for (int j = 0; j < o.cells[0].length; j++) {
                    double sum = 0;
                    for (int k = 0; k < o.cells.length; k++) sum += cells[i][k] * o.cells[k][j];
                    r.cells[i][j] = sum;
                }
            return r;
        }
        Matrix power(int n) {
            Matrix result = identity(cells.length), base = this;
            while (n > 0) {
                if ((n & 1) == 1) result = result.times(base);
                base = base.times(base);
                n >>= 1;
            }
            return result;
        }
        @Override public String toString() {
            StringBuilder sb = new StringBuilder();
            for (double[] row : cells) sb.append(Arrays.toString(row)).append('\n');
            return sb.toString();
        }
    }
    public static void main(String[] args) {
        Matrix f = new Matrix(2, 2);
        f.cells[0][0] = f.cells[0][1] = f.cells[1][0] = 1;
        System.out.println(f.power(10));
    }
}

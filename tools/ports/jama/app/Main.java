package app;

import Jama.CholeskyDecomposition;
import Jama.EigenvalueDecomposition;
import Jama.LUDecomposition;
import Jama.Matrix;
import Jama.QRDecomposition;
import Jama.SingularValueDecomposition;

/** Linear equations, decompositions and what they should give. */
public class Main {
    private static void show(String name, Matrix m) {
        System.out.println(name + " " + m.getRowDimension() + "x" + m.getColumnDimension());
        for (double[] row : m.getArray()) {
            StringBuilder line = new StringBuilder();
            for (double x : row) {
                line.append(String.format("%10.4f", Math.abs(x) < 1e-9 ? 0.0 : x));
            }
            System.out.println(line);
        }
    }

    public static void main(String[] args) {
        Matrix a = new Matrix(new double[][] {{4, 1, 2}, {1, 3, 0}, {2, 0, 5}});
        Matrix b = new Matrix(new double[] {1, 2, 3}, 3);
        Matrix x = a.solve(b);
        show("x", x);
        System.out.println(String.format("%.6f", a.times(x).minus(b).normInf()) + " det " + String.format("%.4f", a.det()) + " rank " + a.rank()
            + " trace " + a.trace() + " cond " + String.format("%.4f", a.cond()));
        LUDecomposition lu = a.lu();
        show("L", lu.getL());
        show("U", lu.getU());
        show("LU - PA", lu.getL().times(lu.getU()).minus(a.getMatrix(lu.getPivot(), 0, 2)));
        QRDecomposition qr = new Matrix(new double[][] {{1, 2}, {3, 4}, {5, 6}}).qr();
        show("QR", qr.getQ().times(qr.getR()));
        CholeskyDecomposition c = a.chol();
        System.out.println("positive definite " + c.isSPD());
        show("LL'", c.getL().times(c.getL().transpose()));
        EigenvalueDecomposition e = a.eig();
        for (double v : e.getRealEigenvalues()) {
            System.out.print(String.format("%.5f ", v));
        }
        System.out.println();
        show("AV - VD", a.times(e.getV()).minus(e.getV().times(e.getD())));
        EigenvalueDecomposition turning = new Matrix(new double[][] {{0, -1, 0}, {1, 0, 0}, {0, 0, 2}}).eig();
        for (int i = 0; i < 3; i++) {
            System.out.print(String.format("%.3f%+.3fi ", turning.getRealEigenvalues()[i], turning.getImagEigenvalues()[i]));
        }
        System.out.println();
        SingularValueDecomposition s = new Matrix(new double[][] {{3, 2, 2}, {2, 3, -2}}).transpose().svd();
        for (double v : s.getSingularValues()) {
            System.out.print(String.format("%.5f ", v));
        }
        System.out.println(s.rank());
        show("inverse", a.inverse());
        show("I", a.times(a.inverse()));
        show("hilbert", Matrix.identity(2, 3).plus(new Matrix(2, 3, 0.5)).arrayTimes(new Matrix(2, 3, 2)));
        try {
            new Matrix(new double[][] {{1, 2}, {2, 4}}).inverse();
        } catch (RuntimeException ex) {
            System.out.println(ex.getMessage());
        }
        try {
            a.times(new Matrix(2, 2));
        } catch (IllegalArgumentException ex) {
            System.out.println(ex.getMessage());
        }
    }
}

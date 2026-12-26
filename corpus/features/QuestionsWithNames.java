// Loops that only find out whether there is one, or whether all are so, where each round gives names
// to what its tests ask for.
public class QuestionsWithNames {
    static boolean free(int[] columns, int row, int column) {
        boolean ok = true;
        for (int above = 0; above < row; above++) {
            int apart = columns[above] - column;
            if (apart == 0 || apart == row - above || apart == above - row) {
                ok = false;
                break;
            }
        }
        return ok;
    }

    static int place(int[] columns, int row) {
        if (row == columns.length) {
            return 1;
        }
        int found = 0;
        for (int column = 0; column < columns.length; column++) {
            if (free(columns, row, column)) {
                columns[row] = column;
                found += place(columns, row + 1);
            }
        }
        return found;
    }

    static boolean hasPair(String text, int by) {
        for (int i = 0; i + 1 < text.length(); i++) {
            char first = text.charAt(i);
            char second = text.charAt(i + 1);
            if (first != ' ' && second - first == by) {
                return true;
            }
        }
        return false;
    }

    static boolean isWave(int[] values) {
        for (int i = 1; i < values.length; i++) {
            int before = values[i - 1];
            boolean up = values[i] > before;
            if (up == (i % 2 == 0)) {
                return false;
            }
        }
        return true;
    }

    static boolean near(double[] values, double to) {
        boolean near = false;
        for (double value : values) {
            double apart = Math.abs(value - to);
            if (apart < 0.5 && apart > 0) {
                near = true;
                break;
            }
        }
        return near;
    }

    // Each round does something else, too.
    static String firstBad(int[] values) {
        int looked = 0;
        boolean bad = false;
        for (int value : values) {
            int half = value / 2;
            looked++;
            if (half * 2 != value) {
                bad = true;
                break;
            }
        }
        return bad + " after " + looked;
    }

    public static void main(String[] args) {
        for (int n = 1; n < 7; n++) {
            System.out.print(place(new int[n], 0) + " ");
        }
        System.out.println();
        System.out.println(hasPair("ad gh", 1) + " " + hasPair("ad gj", 1) + " " + hasPair("", 0));
        System.out.println(isWave(new int[] {1, 3, 2, 5}) + " " + isWave(new int[] {1, 3, 4}) + " " + isWave(new int[0]));
        System.out.println(near(new double[] {1, 2.25}, 2) + " " + near(new double[] {2, 3}, 2));
        System.out.println(firstBad(new int[] {2, 4, 5, 6}) + ", " + firstBad(new int[] {8}));
    }
}

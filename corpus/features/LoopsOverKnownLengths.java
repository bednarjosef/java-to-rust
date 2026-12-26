// Loops over positions, where the array is as long as the loop: made with that many elements, checked
// to have them, or longer. Some need the position as well, some start later or end sooner.
public class LoopsOverKnownLengths {
    static int[] squares(int n) {
        int[] all = new int[n + 1];
        for (int i = 1; i <= n; i++) {
            all[i] = i * i;
        }
        return all;
    }

    static int sumOfFirst(int n) {
        int[] all = squares(n);
        int[] limits = new int[n + 1];
        for (int i = 0; i < n; i++) {
            limits[i] = 20;
        }
        int sum = 0;
        for (int i = 0; i <= n; i++) {
            if (limits[i] > 0 && sum < 1000) {
                sum += limits[i];
            }
        }
        for (int i = 0; i < all.length; i++) {
            sum -= all[i];
        }
        return sum;
    }

    static String check(int[][] square) {
        int n = square.length;
        for (int i = 0; i < n; i++) {
            if (square[i].length != n) {
                return "row " + i + " has " + square[i].length;
            }
            for (int j = 0; j < n; j++) {
                if (square[i][j] < 0) {
                    return "row " + i + " has " + square[i][j];
                }
            }
        }
        return "fine";
    }

    static int[][] table(int rows, int columns) {
        int[][] all = new int[rows][columns];
        for (int i = 0; i < rows; i++) {
            for (int j = 0; j < columns; j++) {
                if (i == j) {
                    continue;
                }
                all[i][j] = i * 10 + j;
            }
        }
        return all;
    }

    static long total(int rows, int columns) {
        int[][] all = table(rows, columns);
        long[] sums = new long[columns];
        for (int i = 0; i < rows; i++) {
            for (int j = 0; j < columns; j++) {
                sums[j] += all[i][j];
            }
        }
        long total = 0;
        for (int j = 0; j < columns; j++) {
            total = total * 3 + sums[j];
        }
        return total;
    }

    // The array gets another one here, which is shorter.
    static int moved(int n) {
        int[] marks = new int[n];
        for (int i = 0; i < n; i++) {
            marks[i] = -1;
        }
        int found = 0;
        for (int i = 0; i < n; i++) {
            try {
                found += marks[i];
            } catch (ArrayIndexOutOfBoundsException e) {
                found += 100;
            }
            if (i == 1) {
                marks = new int[2];
            }
        }
        return found;
    }

    static boolean anyAbove(int[] values, int limit) {
        int n = values.length;
        boolean found = false;
        for (int i = 0; i < n; i++) {
            if (values[i] > limit) {
                found = true;
                break;
            }
        }
        return found;
    }

    public static void main(String[] args) {
        System.out.println(sumOfFirst(4) + " " + sumOfFirst(0));
        System.out.println(check(new int[][] {{1, 2}, {3, 4}}));
        System.out.println(check(new int[][] {{1, 2}, {3, -4}}));
        System.out.println(check(new int[][] {{1, 2}, {3}}));
        System.out.println(total(3, 4) + " " + total(4, 2));
        System.out.println(moved(5));
        System.out.println(anyAbove(squares(5), 24) + " " + anyAbove(squares(5), 25));
    }
}

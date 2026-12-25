import java.util.ArrayList;
import java.util.List;

/** Locals that the program declares once and uses for one thing after the other. */
public class LocalsUsedAgain {
    static List<Integer> spiral(int[][] matrix, int row, int col) {
        int r = 0;
        int c = 0;
        int i;
        List<Integer> result = new ArrayList<>();
        while (r < row && c < col) {
            for (i = c; i < col; i++) {
                result.add(matrix[r][i]);
            }
            r++;
            for (i = r; i < row; i++) {
                result.add(matrix[i][col - 1]);
            }
            col--;
            if (r < row) {
                for (i = col - 1; i >= c; i--) {
                    result.add(matrix[row - 1][i]);
                }
                row--;
            }
            if (c < col) {
                for (i = row - 1; i >= r; i--) {
                    result.add(matrix[i][c]);
                }
                c++;
            }
        }
        return result;
    }

    static void sort(int[] a) {
        int temp;
        int i, j;
        for (i = 0; i < a.length; i++) {
            for (j = i + 1; j < a.length; j++) {
                if (a[j] < a[i]) {
                    temp = a[i];
                    a[i] = a[j];
                    a[j] = temp;
                }
            }
        }
        for (i = 0; i < a.length; i++) {
            System.out.print(a[i] + " ");
        }
        System.out.println();
    }

    static String words(String text) {
        String word = "";
        StringBuilder out = new StringBuilder();
        int last = -1;
        for (String part : text.split(",")) {
            word = part.trim();
            if (word.isEmpty()) {
                continue;
            }
            out.append(word.charAt(0)).append(word.length());
            last = word.length();
        }
        word = out.toString();
        if (last > 3) {
            word = word.toUpperCase();
        }
        return word;
    }

    static int until(int[] a, int stop) {
        int found = -1;
        int i = 0;
        while (true) {
            found = a[i];
            if (found == stop) {
                break;
            }
            i++;
        }
        i = 0;
        for (int x : a) {
            i += x;
        }
        return found * 100 + i;
    }

    public static void main(String[] args) {
        System.out.println(spiral(new int[][] {{1, 2, 3}, {4, 5, 6}, {7, 8, 9}}, 3, 3));
        sort(new int[] {5, 3, 9, 1});
        System.out.println(words("one, two,, three,four"));
        System.out.println(until(new int[] {4, 7, 9}, 7));
    }
}

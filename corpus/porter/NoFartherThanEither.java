import java.util.ArrayList;
import java.util.List;

/** Loops that end at the least of several bounds, each of them a length or a number of its own. */
public class NoFartherThanEither {
    static int sumUpTo(int[] all, int last) {
        int sum = 0;
        for (int i = 0; i <= Math.min(all.length - 1, last); i++) {
            sum += all[i];
        }
        return sum;
    }

    /** How much two words have in common at their beginnings, up to a limit. */
    static int common(String a, String b, int most) {
        int n = 0;
        while (n < Math.min(most, Math.min(a.length(), b.length())) && a.charAt(n) == b.charAt(n)) {
            n++;
        }
        return n;
    }

    /** The cells around one, as far as there are any. */
    static int around(int[][] cells, int row, int column) {
        int sum = 0;
        for (int r = Math.max(0, row - 1); r <= Math.min(cells.length - 1, row + 1); r++) {
            for (int c = Math.max(0, column - 1); c <= Math.min(cells[r].length - 1, column + 1); c++) {
                sum += cells[r][c];
            }
        }
        return sum - cells[row][column];
    }

    static List<String> pages(List<String> lines, int size) {
        List<String> pages = new ArrayList<>();
        for (int from = 0; from < lines.size(); from += size) {
            StringBuilder page = new StringBuilder();
            for (int i = from; i <= Math.min(from + size - 1, lines.size() - 1); i++) {
                page.append(lines.get(i)).append(i % 2 == 0 ? '.' : ',');
            }
            pages.add(page.toString());
        }
        return pages;
    }

    /** Backwards from the least of both, and from nowhere if one is empty. */
    static int lastSame(int[] a, int[] b) {
        for (int i = Math.min(a.length, b.length) - 1; i >= 0; i--) {
            if (a[i] == b[i]) {
                return i;
            }
        }
        return -1;
    }

    public static void main(String[] args) {
        int[] all = {3, 1, 4, 1, 5, 9, 2, 6};
        for (int last : new int[] {-3, -1, 0, 2, 7, 8, Integer.MAX_VALUE}) {
            System.out.println(last + ": " + sumUpTo(all, last) + " " + sumUpTo(new int[0], last));
        }
        System.out.println(common("handed", "handle", 9) + " " + common("handed", "handle", 3)
                + " " + common("", "x", 4) + " " + common("same", "same", 4) + " " + common("a", "a", -1));
        int[][] cells = {{1, 2, 3}, {4, 5, 6, 7}, {8, 9}};
        for (int r = 0; r < cells.length; r++) {
            for (int c = 0; c < cells[r].length; c++) {
                System.out.print(around(cells, r, c) + (c == cells[r].length - 1 ? "\n" : " "));
            }
        }
        List<String> lines = List.of("a", "b", "c", "d", "e", "f", "g");
        for (int size : new int[] {1, 3, 7, 10}) {
            System.out.println(pages(lines, size));
        }
        System.out.println(pages(List.of(), 2));
        System.out.println(lastSame(all, new int[] {3, 1, 5, 1, 6}) + " " + lastSame(all, new int[0])
                + " " + lastSame(all, all) + " " + lastSame(new int[] {1}, new int[] {2, 1}));
    }
}

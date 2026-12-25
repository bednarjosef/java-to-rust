import java.util.ArrayList;
import java.util.List;

// Loops that count through a list: which of them become loops over its elements.
public class LoopsOverElements {
    static class Counter {
        int count;
        int[] seen = new int[4];

        int visit(int depth) {
            if (depth == 0) {
                return 1;
            }
            // The call changes the field that the sum starts from.
            count += visit(depth - 1);
            count++;
            return count;
        }

        // The loop's body changes the array through a call.
        int touch() {
            int sum = 0;
            for (int i = 0; i < seen.length; i++) {
                bump();
                sum = sum * 10 + seen[i];
            }
            return sum;
        }

        void bump() {
            seen[seen.length - 1]++;
        }
    }

    static int sumOf(int[] a) {
        int s = 0;
        for (int i = 0; i < a.length; i++) {
            s += a[i] * a[i];
        }
        return s;
    }

    static String join(List<String> parts) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < parts.size(); i++) {
            if (i > 0) {
                sb.append(", ");
            }
            sb.append(parts.get(i));
        }
        return sb.toString();
    }

    public static void main(String[] args) {
        int[] a = {3, 1, 4, 1, 5};
        System.out.println(sumOf(a) + " " + sumOf(new int[0]));
        // Neighbours, and an element that changes.
        for (int i = 1; i < a.length; i++) {
            a[i] += a[i - 1];
        }
        for (int i = 0; i < a.length; i++) {
            a[i] = a[i] * 2;
        }
        int most = a[0];
        for (int i = 1; i < a.length; i++) {
            if (a[i] > most) {
                most = a[i];
            }
        }
        System.out.println(most);
        // The array is another one half way.
        int[] b = a;
        int total = 0;
        for (int i = 0; i < b.length; i++) {
            total += b[i];
            if (i == 1) {
                b = new int[] {1, 1, 1};
            }
        }
        System.out.println(total);
        // The list grows while the loop runs.
        List<String> words = new ArrayList<>(List.of("a", "bb", "ccc"));
        for (int i = 0; i < words.size(); i++) {
            if (words.get(i).length() == 2) {
                words.add("dddd");
            }
        }
        System.out.println(join(words) + " " + join(new ArrayList<>()));
        int[][] grid = {{1, 2, 3}, {4, 5}, {}};
        for (int r = 0; r < grid.length; r++) {
            int sum = 0;
            for (int c = 0; c < grid[r].length; c++) {
                sum += grid[r][c] * (c + 1);
            }
            System.out.println(r + ": " + sum);
        }
        for (int r = 0; r < grid.length; r++) {
            for (int c = 0; c < grid[r].length; c++) {
                grid[r][c] = 0;
            }
        }
        System.out.println(grid[0][2] + grid[1][1]);
        Counter counter = new Counter();
        System.out.println(counter.visit(3) + " " + counter.count + " " + counter.touch());
        double d = 1.5;
        double before = d++;
        System.out.println(before + d++ + d);
        int y = 2;
        y += y++ + ++y;
        System.out.println(y);
    }
}

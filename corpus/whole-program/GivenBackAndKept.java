import java.util.*;
/** What a return or a declaration assigns first: memos, chains of assignments, lazy values. */
public class GivenBackAndKept {
    static long[] memo = new long[60];
    static long fib(int n) { if (n < 2) return n; if (memo[n] != 0) return memo[n]; return memo[n] = fib(n - 1) + fib(n - 2); }
    static int paths(int[][] seen, int i, int j) { if (i == 0 || j == 0) return 1; return seen[i][j] != 0 ? seen[i][j] : (seen[i][j] = paths(seen, i - 1, j) + paths(seen, i, j - 1)); }
    static Integer[] boxes = new Integer[30];
    static int steps(int n) { if (n <= 1) return 1; if (boxes[n] != null) return boxes[n]; return boxes[n] = steps(n - 1) + steps(n - 2); }
    int last; String text;
    int next(int n) { return last = last * 2 + n; }
    String text() { return text == null ? (text = "made " + last) : text; }
    static class Lazy { private Map<String, Integer> all; Map<String, Integer> all() { if (all == null) { return all = new TreeMap<>(); } return all; } }
    public static void main(String[] args) {
        GivenBackAndKept k = new GivenBackAndKept();
        System.out.println(fib(50) + " " + paths(new int[8][8], 7, 7) + " " + steps(20));
        System.out.println(k.next(3) + " " + k.next(4) + " " + k.text() + k.text());
        int[] a = new int[3];
        int b = a[1] = 7;
        long c = a[2] = b + 1;
        Lazy l = new Lazy();
        l.all().put("x", b);
        System.out.println(b + c + Arrays.toString(a) + l.all());
    }
}

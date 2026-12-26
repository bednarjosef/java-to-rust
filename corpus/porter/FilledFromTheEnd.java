/** Positions that step down right before something is found by them. */
public class FilledFromTheEnd {
    private final int[] cells = new int[8];
    private int top;

    void push(int x) {
        cells[top] = x;
        top++;
    }

    int pop() {
        top--;
        return cells[top];
    }

    int second() {
        int x = cells[--top];
        int y = cells[--top];
        push(y);
        push(x);
        return y;
    }

    static String digits(int n) {
        char[] out = new char[12];
        int at = out.length;
        boolean below = n < 0;
        int left = below ? -n : n;
        do {
            out[--at] = (char) ('0' + left % 10);
            left /= 10;
        } while (left != 0);
        if (below) {
            at--;
            out[at] = '-';
        }
        return new String(out, at, out.length - at);
    }

    static String common(String a, String b) {
        int[][] most = new int[a.length() + 1][b.length() + 1];
        for (int i = 1; i <= a.length(); i++) {
            for (int j = 1; j <= b.length(); j++) {
                most[i][j] = a.charAt(i - 1) == b.charAt(j - 1)
                        ? most[i - 1][j - 1] + 1
                        : Math.max(most[i - 1][j], most[i][j - 1]);
            }
        }
        int length = most[a.length()][b.length()];
        char[] out = new char[length];
        int k = length;
        int i = a.length();
        int j = b.length();
        while (i > 0 && j > 0) {
            if (a.charAt(i - 1) == b.charAt(j - 1)) {
                k--;
                out[k] = a.charAt(i - 1);
                i--;
                j--;
            } else if (most[i - 1][j] >= most[i][j - 1]) {
                i--;
            } else {
                j--;
            }
        }
        return length + ":" + new String(out) + ":" + k;
    }

    /** What is counted down here can be below zero, and nothing asks for an element then. */
    static int until(int[] a, int steps) {
        int at = a.length;
        for (int s = 0; s < steps; s++) {
            at--;
        }
        return at < 0 ? at : a[at];
    }

    public static void main(String[] args) {
        FilledFromTheEnd it = new FilledFromTheEnd();
        it.push(4);
        it.push(5);
        it.push(6);
        System.out.println(it.second() + " " + it.pop() + " " + it.pop() + " " + it.top + " " + it.pop() + " " + it.top);
        System.out.println(digits(0) + " " + digits(1907) + " " + digits(-52) + " " + digits(Integer.MAX_VALUE));
        System.out.println(common("nematode knowledge", "empty bottle") + " " + common("", "a") + " " + common("a", "b"));
        System.out.println(until(new int[] {7, 8}, 1) + " " + until(new int[] {7, 8}, 2) + " " + until(new int[0], 3));
    }
}

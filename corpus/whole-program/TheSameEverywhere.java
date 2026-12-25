import java.util.Arrays;

/** Arrays whose elements all get the same value, by a loop or by the library. */
public class TheSameEverywhere {
    static final int FAR = 1 << 20;

    /** The shortest ways between places. */
    static class Ways {
        private final int[][] length;
        private final int[] before;
        private boolean[] seen;

        Ways(int places) {
            length = new int[places][places];
            before = new int[places];
            for (int i = 0; i < places; i++) {
                for (int j = 0; j < places; j++) {
                    length[i][j] = FAR;
                }
            }
            Arrays.fill(before, -1);
        }

        void add(int a, int b, int way) {
            length[a][b] = way;
            length[b][a] = way;
        }

        int[] from(int start) {
            int places = before.length;
            int[] best = new int[places];
            for (int i = 0; i < best.length; i++) {
                best[i] = FAR;
            }
            seen = new boolean[places + 1];
            Arrays.fill(seen, true);
            best[start] = 0;
            for (int round = 0; round < places; round++) {
                int next = -1;
                for (int i = 0; i < places; i++) {
                    if (seen[i] && (next < 0 || best[i] < best[next])) {
                        next = i;
                    }
                }
                seen[next] = false;
                for (int i = 0; i < places; i++) {
                    if (best[next] + length[next][i] < best[i]) {
                        best[i] = best[next] + length[next][i];
                        before[i] = next;
                    }
                }
            }
            return best;
        }

        void forget() {
            for (int i = 0; i < length.length; i++) {
                for (int j = 0; j < length[i].length; j++) {
                    length[i][j] = FAR;
                }
            }
            for (int i = 0; i < before.length; i++) {
                before[i] = -1;
            }
        }
    }

    static char[][] board(int rows, int columns) {
        char[][] board = new char[rows][columns];
        for (char[] row : board) {
            Arrays.fill(row, '.');
        }
        board[1][2] = '#';
        return board;
    }

    /** Every one is the size of the array that it is in. */
    static double[] shares(int n) {
        double[] shares = new double[n];
        double one = 1.0 / n;
        for (int i = 0; i < n; i++) {
            shares[i] = one;
        }
        shares[0] += 1;
        return shares;
    }

    /** Not all of them: the last one keeps what it had. */
    static long[] almost(int n) {
        long[] some = new long[n + 1];
        for (int i = 0; i < n; i++) {
            some[i] = 7L;
        }
        return some;
    }

    static void clear(int[] numbers, int with) {
        for (int i = 0; i < numbers.length; i++) {
            numbers[i] = with;
        }
    }

    public static void main(String[] args) {
        Ways ways = new Ways(5);
        ways.add(0, 1, 4);
        ways.add(1, 2, 1);
        ways.add(0, 2, 9);
        ways.add(2, 3, 2);
        System.out.println(Arrays.toString(ways.from(0)) + " " + Arrays.toString(ways.before));
        ways.forget();
        System.out.println(Arrays.toString(ways.from(1)) + " " + Arrays.toString(ways.before));
        for (char[] row : board(3, 4)) {
            System.out.println(new String(row));
        }
        System.out.println(Arrays.toString(shares(4)) + " " + Arrays.toString(almost(3)));
        int[] numbers = {4, 5, 6};
        clear(numbers, 2);
        System.out.println(Arrays.toString(numbers));
        clear(numbers, numbers.length);
        System.out.println(Arrays.toString(numbers));
    }
}

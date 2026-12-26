/** Loops in loops that look for one thing, and end when they have it. */
public class LoopsInLoopsThatLook {
    static boolean has(int[][] board, int piece) {
        for (int[] row : board) {
            for (int one : row) {
                if (one == piece) {
                    return true;
                }
            }
        }
        return false;
    }

    static boolean repeats(String text) {
        for (int i = 0; i < text.length(); i++) {
            for (int j = i + 1; j < text.length(); j++) {
                if (text.charAt(i) == text.charAt(j)) {
                    return true;
                }
            }
        }
        return false;
    }

    static boolean isDiagonal(int[][] board) {
        for (int i = 0; i < board.length; i++) {
            for (int j = 0; j < board.length; j++) {
                if (i != j && board[i][j] != 0) {
                    return false;
                }
            }
        }
        return true;
    }

    static boolean isMirrored(int[][] board) {
        for (int i = 0; i < board.length; i++) {
            if (board[i][i] < 0) {
                continue;
            }
            for (int j = 0; j < i; j++) {
                if (board[i][j] != board[j][i]) {
                    return false;
                }
            }
        }
        return true;
    }

    static int looked;

    static boolean asks(int a, int b) {
        looked++;
        return a * b == 6;
    }

    /** How often it asks shows. */
    static boolean finds(int upTo) {
        for (int a = 1; a <= upTo; a++) {
            for (int b = 1; b <= upTo; b++) {
                if (asks(a, b)) {
                    return true;
                }
            }
        }
        return false;
    }

    /** What comes after the inner loop belongs to the outer one. */
    static boolean emptyRow(int[][] board) {
        for (int[] row : board) {
            boolean empty = true;
            for (int one : row) {
                if (one != 0) {
                    empty = false;
                    break;
                }
            }
            if (empty) {
                return true;
            }
        }
        return false;
    }

    public static void main(String[] args) {
        int[][] board = {{1, 0, 0}, {0, 5, 0}, {0, 0, 9}};
        int[][] other = {{1, 2, 0}, {2, -5, 7}, {0, 3, 9}};
        System.out.println(has(board, 9) + " " + has(board, 8) + " " + has(other, -5));
        System.out.println(repeats("abc") + " " + repeats("abca") + " " + repeats(""));
        System.out.println(isDiagonal(board) + " " + isDiagonal(other));
        System.out.println(isMirrored(board) + " " + isMirrored(other));
        System.out.println(finds(5) + " " + looked + " " + finds(2) + " " + looked);
        System.out.println(emptyRow(board) + " " + emptyRow(new int[][] {{1}, {0, 0}}));
    }
}

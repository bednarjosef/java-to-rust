/** Loops that count without saying so in their heads, or with a variable that they share. */
public class CountedByHand {
    static final int[] PLACES = {3, 1, 0, 2};

    static String picked(String text) {
        StringBuilder out = new StringBuilder();
        int i;
        for (i = 0; i < 4; i++) {
            out.append(text.charAt(PLACES[i]));
        }
        String half = out.substring(0, 2);
        for (i = 0; i < 4; i += 2) {
            out.append(half).append(i);
        }
        out.append('/');
        for (i = 3; i >= 0; i--) {
            out.append(out.charAt(i));
        }
        return out.toString();
    }

    static int[][] table(int[][] of) {
        int[][] out = new int[of.length][3];
        for (int row = 0; row < of.length; row++) {
            int column = 0;
            while (column < of[row].length) {
                if (of[row][column] < 0) {
                    out[row][column] = -1;
                } else {
                    out[row][column] = of[row][column] * row;
                }
                column++;
            }
        }
        return out;
    }

    /** How far the loop got is what it is for. */
    static int leading(int[] of) {
        int i = 0;
        while (i < of.length) {
            if (of[i] != 0) {
                break;
            }
            i++;
        }
        return i;
    }

    /** `continue` goes past the step. */
    static int skipping(int limit) {
        int i = 0;
        int turns = 0;
        while (i < limit) {
            turns++;
            if (turns % 3 == 0) {
                continue;
            }
            i++;
        }
        return turns;
    }

    static int down(int from) {
        int sum = 0;
        int left = from;
        while (left > 0) {
            sum = sum * 10 + left;
            left--;
        }
        left = sum % 7;
        return sum + left;
    }

    static String nested(int size) {
        StringBuilder out = new StringBuilder();
        int i = 1;
        int j;
        while (i <= size) {
            j = size;
            while (j > i) {
                out.append('.');
                j--;
            }
            j = 0;
            while (j < i) {
                out.append(j);
                j++;
            }
            out.append('|');
            i++;
        }
        return out.toString();
    }

    public static void main(String[] args) {
        System.out.println(picked("abcd"));
        for (int[] row : table(new int[][] {{1, 2, 3}, {-4, 5}, {}, {7, -8, 9}})) {
            System.out.println(row[0] + " " + row[1] + " " + row[2]);
        }
        System.out.println(leading(new int[] {0, 0, 5, 0}) + " " + leading(new int[2]) + " " + leading(new int[0]));
        System.out.println(skipping(7) + " " + down(4) + " " + nested(3));
    }
}

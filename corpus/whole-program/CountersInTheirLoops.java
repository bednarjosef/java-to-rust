import java.util.Arrays;
public class CountersInTheirLoops {
    static final int WORDS = 12;
    private final int[] words = new int[WORDS];
    private int index;

    static boolean[] mask(int stride, int rows, boolean full) {
        boolean[] grid = new boolean[stride * rows];
        for (int i = 0; i < grid.length; i += 3) grid[i] = true;
        for (int i = 0; i < stride; i++) grid[stride + i] = true;
        if (full) {
            for (int r = 0; r < rows; r++) {
                boolean whole = true;
                for (int c = 0; c < stride; c++) {
                    whole &= grid[r * stride + c];
                }
                if (!whole) {
                    Arrays.fill(grid, r * stride, (r + 1) * stride, false);
                }
            }
        }
        return grid;
    }

    static int crossed(int[] occupied, int low, int high) {
        int found = 0;
        for (int x = Math.max(low, 0), last = Math.min(high, occupied.length - 1); x <= last; x++) {
            for (int rows = occupied[x] & 0xff; rows != 0; rows &= rows - 1) {
                if (Integer.numberOfTrailingZeros(rows) == x) {
                    continue;
                }
                found += x;
            }
        }
        return found;
    }

    static int middle(String text) {
        for (int i = 0, j = text.length() - 1; i < j; i++, j--) {
            if (text.charAt(i) != text.charAt(j)) {
                return i;
            }
        }
        return -1;
    }

    int next(int bound) {
        if (bound < 1) return 0;
        if (index == 0) {
            for (int i = 0; i < WORDS; i++) {
                int next = words[i == WORDS - 1 ? 0 : i + 1];
                int far = words[i < 7 ? i + 4 : i - 7];
                int y = words[i] & Integer.MIN_VALUE | next & 0x7ffffffe;
                y = far ^ y >> 1;
                words[i] = (next & 1) != 0 ? y ^ 0x9908b0df : y;
            }
        }
        int y = words[index];
        y ^= y >> 11;
        index = (index + 1) % WORDS;
        return (y & Integer.MAX_VALUE) % bound;
    }

    public static void main(String[] args) {
        System.out.println(Arrays.toString(mask(4, 3, args.length == 0)));
        CountersInTheirLoops r = new CountersInTheirLoops();
        for (int i = 0; i < WORDS; i++) r.words[i] = i * 77777777;
        for (int i = 0; i < 30; i++) System.out.print(r.next(100) + " ");
        System.out.println();
        System.out.println(crossed(new int[] {5, 7, 12, 3, 255}, -2, 9));
        System.out.println(middle("reliever") + " " + middle("level") + " " + middle("abcdxba"));
    }
}

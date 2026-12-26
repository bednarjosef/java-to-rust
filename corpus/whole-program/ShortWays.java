import java.util.Arrays;

/** Helpers that only pass on what they are given, as libraries have them for all kinds of callers. */
public class ShortWays {
    static final int NOT_FOUND = -1;

    static int count(int[] cells) {
        return cells == null ? 0 : cells.length;
    }

    static boolean isNone(int[] cells) {
        return count(cells) == 0;
    }

    static boolean isSome(int[] cells) {
        return !isNone(cells);
    }

    static int find(String text, String mark, int from) {
        for (int i = Math.max(from, 0); i <= text.length() - mark.length(); i++) {
            if (text.startsWith(mark, i)) {
                return i;
            }
        }
        return NOT_FOUND;
    }

    static int search(String text, String mark, int from) {
        return find(text, mark, from);
    }

    static int search(String text, String mark) {
        return search(text, mark, 0);
    }

    static boolean has(String text, String mark) {
        return search(text, mark) != NOT_FOUND;
    }

    static int[] copy(int[] cells) {
        return cells.clone();
    }

    static int[] with(int[] cells, int cell) {
        if (isNone(cells)) {
            return new int[] {cell};
        }
        int[] out = Arrays.copyOf(cells, count(cells) + 1);
        out[count(cells)] = cell;
        return out;
    }

    static int[] without(int[] cells, int at) {
        int[] out = new int[count(cells) - 1];
        System.arraycopy(cells, 0, out, 0, at);
        System.arraycopy(cells, at + 1, out, at, count(cells) - at - 1);
        return out;
    }

    static int[] turned(int[] cells) {
        int[] out = copy(cells);
        for (int i = 0, j = count(out) - 1; i < j; i++, j--) {
            int held = out[i];
            out[i] = out[j];
            out[j] = held;
        }
        return out;
    }

    static String row(int[] cells) {
        return isSome(cells) ? Arrays.toString(cells) + " " + count(cells) : "none";
    }

    public static void main(String[] args) {
        int[] cells = {};
        for (int i = 1; i < 6; i++) {
            cells = with(cells, i * i);
        }
        System.out.println(row(cells) + ", " + row(turned(cells)) + ", " + row(new int[0]));
        int[] kept = copy(cells);
        cells[0] = 7;
        System.out.println(row(without(kept, 1)) + ", " + row(without(cells, 4)));
        String text = "to be or not to be";
        System.out.println(search(text, "be") + " " + search(text, "be", 4) + " " + search(text, "bee"));
        System.out.println(has(text, "not") + " " + has(text, "knot") + " " + (search(text, "to", 1) - find(text, "o", 9)));
    }
}

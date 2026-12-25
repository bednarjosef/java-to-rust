import java.util.Arrays;

/** Parts of arrays that are copied from one to another, or within one. */
public class PartsCopied {
    static int[] grown(int[] numbers, int more) {
        int[] all = new int[numbers.length + more];
        System.arraycopy(numbers, 0, all, 0, numbers.length);
        return all;
    }

    static int[] without(int[] numbers, int at) {
        int[] rest = new int[numbers.length - 1];
        System.arraycopy(numbers, 0, rest, 0, at);
        System.arraycopy(numbers, at + 1, rest, at, numbers.length - at - 1);
        return rest;
    }

    static void through(int[] numbers, int[] help, int low, int high) {
        System.arraycopy(numbers, low, help, low, high - low);
        numbers[low] = help[high - 1];
        System.arraycopy(help, 0, numbers, 0, help.length);
        System.arraycopy(numbers, low, numbers, low + 1, high - low - 1);
        System.arraycopy(numbers, low, help, 0, numbers.length - low);
    }

    static String[] shifted(String[] words, String first) {
        System.arraycopy(words, 0, words, 1, words.length - 1);
        words[0] = first;
        return words;
    }

    /** Row by row, and with numbers that may be none of the array's. */
    static String rows(int[] numbers, int count) {
        int[][] rows = new int[2][numbers.length];
        try {
            System.arraycopy(numbers, 0, rows[0], 0, count);
            System.arraycopy(numbers, 1, rows[1], 0, count - 1);
            return Arrays.deepToString(rows);
        } catch (ArrayIndexOutOfBoundsException e) {
            return "not " + count + " " + rows[0][0];
        }
    }

    public static void main(String[] args) {
        int[] numbers = {1, 2, 3, 4, 5};
        System.out.println(Arrays.toString(grown(numbers, 2)) + " " + Arrays.toString(without(numbers, 2)));
        through(numbers, new int[5], 1, 4);
        System.out.println(Arrays.toString(numbers));
        System.out.println(Arrays.toString(shifted(new String[] {"a", "b", "c"}, "new")));
        System.out.println(rows(numbers, 3) + " " + rows(numbers, 6) + " " + rows(numbers, -1));
    }
}

/** Arrays that methods only look at: constants, buffers that change, and what is worked out. */
public class LentArrays {
    static final char[] DIGITS = {'0', '1', '2', '3', '4', '5', '6', '7', '8', '9'};
    static final char[] LINE = {'-', '+', '-'};
    static final int[] SIZES = {3, 1, 2};

    /** Collects what is written in a buffer of its own, and hands it on when that is full. */
    static class Buffered {
        private final char[] buffer = new char[8];
        private final StringBuilder out;
        private int fill;
        private int flushes;

        Buffered(StringBuilder out) {
            this.out = out;
        }

        void write(char[] from, int start, int length) {
            if (fill > buffer.length - length) {
                flush();
                if (length > buffer.length) {
                    put(from, start, length);
                    return;
                }
            }
            for (int i = 0; i < length; i++) {
                buffer[fill + i] = from[start + i];
            }
            fill += length;
        }

        void write(char[] all) {
            write(all, 0, all.length);
        }

        void put(char[] from, int start, int length) {
            for (int i = start; i < start + length; i++) {
                out.append(from[i]);
            }
        }

        void flush() {
            put(buffer, 0, fill);
            fill = 0;
            flushes++;
        }
    }

    static int sum(int[] numbers) {
        int sum = 0;
        for (int n : numbers) {
            sum += n;
        }
        return sum;
    }

    static int largest(int[] numbers) {
        int most = Integer.MIN_VALUE;
        for (int i = 0; i < numbers.length; i++) {
            most = Math.max(most, numbers[i]);
        }
        return most;
    }

    static String shown(int[] numbers) {
        if (numbers == null) {
            return "none";
        }
        return "sum " + sum(numbers) + ", most " + largest(numbers);
    }

    static int[] grown(int[] from, int by) {
        int[] more = from.clone();
        for (int i = 0; i < more.length; i++) {
            more[i] += by;
        }
        return more;
    }

    public static void main(String[] args) {
        StringBuilder text = new StringBuilder();
        Buffered out = new Buffered(text);
        out.write(LINE);
        for (int i = 0; i < 4; i++) {
            out.write(DIGITS, i, 2);
        }
        out.write(DIGITS);
        char[] own = new char[3];
        for (int round = 0; round < 2; round++) {
            for (int i = 0; i < own.length; i++) {
                own[i] = (char) ('a' + round * 3 + i);
            }
            out.write(own);
        }
        out.flush();
        System.out.println(text + " " + out.flushes);

        int[] counts = new int[4];
        for (int i = 0; i < 9; i++) {
            counts[i % counts.length] += i;
        }
        System.out.println(shown(SIZES) + "; " + shown(counts) + "; " + shown(grown(SIZES, 10)) + "; " + shown(null));
        counts[1] = 100;
        System.out.println(shown(counts) + "; " + SIZES[grown(SIZES, -1)[1]]);
    }
}

public class ShiftsWithoutSigns {
    static int spread(int h) {
        return h ^ (h >>> 16);
    }

    static int digits(int n) {
        return (n >>> 28 & 15) * 100 + (n >>> 4 & 0xf) * 10 + (n & 15);
    }

    static int folded(long n) {
        return (int) (n ^ (n >>> 32));
    }

    static int upper(long n) {
        return (int) (n >>> 33);
    }

    static boolean isBit(long word, int i) {
        return (word >>> i & 1) != 0;
    }

    static String hex(int n) {
        StringBuilder out = new StringBuilder();
        for (int shift = 28; shift >= 0; shift -= 4) {
            out.append("0123456789abcdef".charAt((n >>> shift) & 0xf));
        }
        return out.toString();
    }

    /** The sum could be too large with a sign where it is not without one, or the other way around. */
    static int sum(int a, int b) {
        return ((a >>> 1) + b) & 0xff;
    }

    static class Numbers {
        private int state;

        Numbers(int state) {
            this.state = state;
        }

        int next(int below) {
            state = state * 1103515245 + 12345;
            return (state >>> 16 & 32767) % below;
        }
    }

    public static void main(String[] args) {
        int[] all = {0, 1, -1, 255, 65536, -65536, 123456789, Integer.MAX_VALUE, Integer.MIN_VALUE};
        for (int n : all) {
            long wide = n * 4294967296L ^ 7;
            System.out.println(spread(n) + " " + digits(n) + " " + folded(wide) + " " + upper(wide) + " " + hex(n)
                + " " + (byte) (n >>> 24) + " " + (short) (n >>> 16) + " " + (int) (char) (n >>> 8) + " " + (n >>> 9)
                + " " + (n >>> 31 == 0) + " " + (n >>> 20 != 0) + " " + sum(n, -5) + " " + (n >>> 3) % 7);
            System.out.println(isBit(wide, 0) + " " + isBit(wide, 63) + " " + isBit(wide, 32) + " " + (n >>> 30 & 7)
                + " " + (n >>> 40 & 0xffffff) + " " + ((long) (n >>> 4) & 0xffffffffL));
        }
        Numbers numbers = new Numbers(-5);
        for (int i = 0; i < 8; i++) {
            System.out.print(numbers.next(10) + " ");
        }
        System.out.println();
    }
}

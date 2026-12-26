package library.java.lang;

/** Methods of {@code java.lang.Integer}. */
public final class IntegerMethods {
    private IntegerMethods() {}

    /** The number that the text says, which can start with a sign, and with {@code 0x}, {@code #} or {@code 0}. */
    public static int decode(String text) {
        boolean minus = text.startsWith("-");
        String digits = minus || text.startsWith("+") ? text.substring(1) : text;
        int radix = 10;
        if (digits.startsWith("0x") || digits.startsWith("0X")) {
            digits = digits.substring(2);
            radix = 16;
        } else if (digits.startsWith("#")) {
            digits = digits.substring(1);
            radix = 16;
        } else if (digits.startsWith("0") && digits.length() > 1) {
            digits = digits.substring(1);
            radix = 8;
        }
        if (digits.startsWith("-") || digits.startsWith("+")) {
            throw new NumberFormatException("Sign character in wrong position");
        }
        return Integer.parseInt(minus ? "-" + digits : digits, radix);
    }

    public static int parseInt(CharSequence text, int from, int to, int radix) {
        return Integer.parseInt(text.subSequence(from, to).toString(), radix);
    }

    public static String toUnsignedString(int number, int radix) {
        return Long.toString(Integer.toUnsignedLong(number), radix);
    }

    /** The bits of the number that the mask has, moved together. */
    public static int compress(int number, int mask) {
        int out = 0;
        int at = 0;
        for (int left = mask; left != 0; left &= left - 1) {
            if ((number & left & -left) != 0) {
                out |= 1 << at;
            }
            at++;
        }
        return out;
    }

    /** The lowest bits of the number, put where the mask has bits. */
    public static int expand(int number, int mask) {
        int out = 0;
        int rest = number;
        for (int left = mask; left != 0; left &= left - 1) {
            if ((rest & 1) != 0) {
                out |= left & -left;
            }
            rest >>>= 1;
        }
        return out;
    }

    public static int parseUnsignedInt(CharSequence text, int from, int to, int radix) {
        return Integer.parseUnsignedInt(text.subSequence(from, to).toString(), radix);
    }
}

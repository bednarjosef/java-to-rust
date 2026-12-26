package library.java.lang;

/** Methods of {@code java.lang.Long}. */
public final class LongMethods {
    private LongMethods() {}

    /** The number that the text says, which can start with a sign, and with {@code 0x}, {@code #} or {@code 0}. */
    public static long decode(String text) {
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
        return Long.parseLong(minus ? "-" + digits : digits, radix);
    }

    public static long parseLong(CharSequence text, int from, int to, int radix) {
        return Long.parseLong(text.subSequence(from, to).toString(), radix);
    }

    /** The bits of the number that the mask has, moved together. */
    public static long compress(long number, long mask) {
        long out = 0;
        int at = 0;
        for (long left = mask; left != 0; left &= left - 1) {
            if ((number & left & -left) != 0) {
                out |= 1L << at;
            }
            at++;
        }
        return out;
    }

    /** The lowest bits of the number, put where the mask has bits. */
    public static long expand(long number, long mask) {
        long out = 0;
        long rest = number;
        for (long left = mask; left != 0; left &= left - 1) {
            if ((rest & 1) != 0) {
                out |= left & -left;
            }
            rest >>>= 1;
        }
        return out;
    }
    /** The digits of the number, taken for one without a sign. */
    public static String toUnsignedString(long number, int radix) {
        if (number >= 0) {
            return Long.toString(number, radix);
        }
        return Long.toString(Long.divideUnsigned(number, radix), radix) + Character.forDigit((int) Long.remainderUnsigned(number, radix), radix);
    }

    public static long parseUnsignedLong(CharSequence text, int from, int to, int radix) {
        return Long.parseUnsignedLong(text.subSequence(from, to).toString(), radix);
    }
}

package library.java.lang;

/** Methods of {@code java.lang.Double}. */
public final class DoubleMethods {
    private DoubleMethods() {}

    /** The number to the base 16, with the power of two that it is times. */
    public static String toHexString(double number) {
        if (Double.isNaN(number)) {
            return "NaN";
        }
        long bits = Double.doubleToLongBits(number);
        String sign = bits < 0 ? "-" : "";
        if (Double.isInfinite(number)) {
            return sign + "Infinity";
        }
        long digits = bits & (1L << 52) - 1;
        int power = (int) (bits >>> 52) & 0x7ff;
        String hex = Long.toHexString(digits | 1L << 52).substring(1);
        int length = hex.length();
        while (length > 1 && hex.charAt(length - 1) == '0') {
            length--;
        }
        int first = power == 0 ? 0 : 1;
        int times = power > 0 ? power - 1023 : digits == 0 ? 0 : -1022;
        return sign + "0x" + first + "." + hex.substring(0, length) + "p" + times;
    }
}

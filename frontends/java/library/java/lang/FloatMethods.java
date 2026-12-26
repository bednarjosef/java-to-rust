package library.java.lang;

/** Methods of {@code java.lang.Float}. */
public final class FloatMethods {
    private FloatMethods() {}

    /** The number to the base 16, with the power of two that it is times. */
    public static String toHexString(float number) {
        if (Float.isNaN(number)) {
            return "NaN";
        }
        int bits = Float.floatToIntBits(number);
        String sign = bits < 0 ? "-" : "";
        if (Float.isInfinite(number)) {
            return sign + "Infinity";
        }
        int digits = bits & (1 << 23) - 1;
        int power = bits >>> 23 & 0xff;
        String hex = Integer.toHexString(digits << 1 | 1 << 24).substring(1);
        int length = hex.length();
        while (length > 1 && hex.charAt(length - 1) == '0') {
            length--;
        }
        int first = power == 0 ? 0 : 1;
        int times = power > 0 ? power - 127 : digits == 0 ? 0 : -126;
        return sign + "0x" + first + "." + hex.substring(0, length) + "p" + times;
    }
}

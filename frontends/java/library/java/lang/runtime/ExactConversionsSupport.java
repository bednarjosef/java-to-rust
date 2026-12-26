package library.java.lang.runtime;

/** Whether a number is still the same after it has become one of another type. */
public final class ExactConversionsSupport {
    private ExactConversionsSupport() {
    }

    /** Whether a number is the negative zero, which no whole number is. */
    private static boolean isMinusZero(double n) {
        return n == 0 && 1 / n < 0;
    }

    public static boolean isIntToByteExact(int n) {
        return java.lang.runtime.ExactConversionsSupport.isIntToByteExact(n);
    }

    public static boolean isIntToShortExact(int n) {
        return java.lang.runtime.ExactConversionsSupport.isIntToShortExact(n);
    }

    public static boolean isIntToCharExact(int n) {
        return java.lang.runtime.ExactConversionsSupport.isIntToCharExact(n);
    }

    public static boolean isLongToByteExact(long n) {
        return java.lang.runtime.ExactConversionsSupport.isLongToByteExact(n);
    }

    public static boolean isLongToShortExact(long n) {
        return java.lang.runtime.ExactConversionsSupport.isLongToShortExact(n);
    }

    public static boolean isLongToCharExact(long n) {
        return java.lang.runtime.ExactConversionsSupport.isLongToCharExact(n);
    }

    public static boolean isLongToIntExact(long n) {
        return java.lang.runtime.ExactConversionsSupport.isLongToIntExact(n);
    }

    public static boolean isIntToFloatExact(int n) {
        return n == (long) (float) n;
    }

    public static boolean isLongToFloatExact(long n) {
        return n == (long) (float) n && n != Long.MAX_VALUE;
    }

    public static boolean isLongToDoubleExact(long n) {
        return n == (long) (double) n && n != Long.MAX_VALUE;
    }

    public static boolean isFloatToByteExact(float n) {
        return n == (byte) n && !isMinusZero(n);
    }

    public static boolean isFloatToShortExact(float n) {
        return n == (short) n && !isMinusZero(n);
    }

    public static boolean isFloatToCharExact(float n) {
        return n == (char) n && !isMinusZero(n);
    }

    public static boolean isFloatToIntExact(float n) {
        return (double) n == (int) n && !isMinusZero(n);
    }

    public static boolean isFloatToLongExact(float n) {
        return n == (long) n && n != 0x1p63f && !isMinusZero(n);
    }

    public static boolean isDoubleToByteExact(double n) {
        return n == (byte) n && !isMinusZero(n);
    }

    public static boolean isDoubleToShortExact(double n) {
        return n == (short) n && !isMinusZero(n);
    }

    public static boolean isDoubleToCharExact(double n) {
        return n == (char) n && !isMinusZero(n);
    }

    public static boolean isDoubleToIntExact(double n) {
        return n == (int) n && !isMinusZero(n);
    }

    public static boolean isDoubleToLongExact(double n) {
        return n == (long) n && n != 0x1p63 && !isMinusZero(n);
    }

    public static boolean isDoubleToFloatExact(double n) {
        return n == (float) n || n != n;
    }
}

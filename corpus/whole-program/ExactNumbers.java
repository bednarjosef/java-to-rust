import java.lang.runtime.ExactConversionsSupport;

/** Finds the smallest type that a number fits in. */
public class ExactNumbers {
    static String smallest(long n) {
        if (ExactConversionsSupport.isLongToByteExact(n)) {
            return "byte";
        }
        if (ExactConversionsSupport.isLongToCharExact(n)) {
            return "char";
        }
        return ExactConversionsSupport.isLongToIntExact(n) ? "int" : ExactConversionsSupport.isLongToDoubleExact(n) ? "double" : "long";
    }

    static String smallest(double n) {
        String out = ExactConversionsSupport.isDoubleToIntExact(n) ? "int"
                : ExactConversionsSupport.isDoubleToLongExact(n) ? "long"
                : ExactConversionsSupport.isDoubleToFloatExact(n) ? "float" : "double";
        return out + (ExactConversionsSupport.isDoubleToByteExact(n) ? "!" : "");
    }

    static String fits(int n, float f) {
        return ExactConversionsSupport.isIntToFloatExact(n) + "/" + ExactConversionsSupport.isFloatToShortExact(f)
                + "/" + ExactConversionsSupport.isFloatToLongExact(f);
    }

    public static void main(String[] args) {
        long[] whole = {5, -5, 200, 70_000, -70_000, 1L << 40, (1L << 60) + 1, Long.MAX_VALUE, Long.MIN_VALUE};
        for (long n : whole) {
            System.out.println(n + " " + smallest(n));
        }
        double[] parts = {5, -0.0, 0.5, 0.1, 300, 1e10, 9.223372036854775807e18, Double.NaN, Double.NEGATIVE_INFINITY};
        for (double n : parts) {
            System.out.println(smallest(n));
        }
        System.out.println(fits(16_777_217, 2.5f) + " " + fits(16_777_216, 40_000f) + " " + fits(-3, -3f));
    }
}

package library.java.math;

import java.math.BigInteger;

/** A decimal number of any size: a whole number, and how many of its digits come after the point. */
public final class BigDecimal implements Comparable<BigDecimal> {
    public static final BigDecimal ZERO = new BigDecimal(BigInteger.ZERO, 0);
    public static final BigDecimal ONE = new BigDecimal(BigInteger.ONE, 0);
    public static final BigDecimal TWO = new BigDecimal(BigInteger.TWO, 0);
    public static final BigDecimal TEN = new BigDecimal(BigInteger.TEN, 0);

    public static final int ROUND_UP = 0;
    public static final int ROUND_DOWN = 1;
    public static final int ROUND_CEILING = 2;
    public static final int ROUND_FLOOR = 3;
    public static final int ROUND_HALF_UP = 4;
    public static final int ROUND_HALF_DOWN = 5;
    public static final int ROUND_HALF_EVEN = 6;
    public static final int ROUND_UNNECESSARY = 7;

    private final BigInteger digits;
    private final int scale;

    public BigDecimal(BigInteger digits, int scale) {
        this.digits = digits;
        this.scale = scale;
    }

    public BigDecimal(BigInteger value) {
        this(value, 0);
    }

    public BigDecimal(int value) {
        this(BigInteger.valueOf(value), 0);
    }

    public BigDecimal(long value) {
        this(BigInteger.valueOf(value), 0);
    }

    public BigDecimal(String text) {
        int end = Math.max(text.indexOf('e'), text.indexOf('E'));
        String number = end < 0 ? text : text.substring(0, end);
        int exponent = end < 0 ? 0 : Integer.parseInt(text.substring(end + 1));
        int point = number.indexOf('.');
        String whole = point < 0 ? number : number.substring(0, point) + number.substring(point + 1);
        boolean signed = whole.startsWith("-") || whole.startsWith("+");
        for (int i = signed ? 1 : 0; i < whole.length(); i++) {
            if (!Character.isDigit(whole.charAt(i))) {
                throw new NumberFormatException("Character " + whole.charAt(i)
                        + " is neither a decimal digit number, decimal point, nor \"e\" notation exponential mark.");
            }
        }
        if (whole.length() == (signed ? 1 : 0)) {
            throw new NumberFormatException("No digits found.");
        }
        this.digits = new BigInteger(whole.startsWith("+") ? whole.substring(1) : whole);
        this.scale = (point < 0 ? 0 : number.length() - point - 1) - exponent;
    }

    /** All the digits of the number that is nearest to what the program wrote: 0.1 has 55 of them. */
    public BigDecimal(double value) {
        if (Double.isNaN(value) || Double.isInfinite(value)) {
            throw new NumberFormatException("Infinite or NaN");
        }
        long bits = Double.doubleToLongBits(value);
        int raised = (int) (bits >> 52 & 0x7ffL);
        long part = raised == 0 ? (bits & 0xfffffffffffffL) << 1 : bits & 0xfffffffffffffL | 0x10000000000000L;
        int zeros = part == 0 ? 0 : Long.numberOfTrailingZeros(part);
        int power = part == 0 ? 0 : raised - 1075 + zeros;
        BigInteger size = BigInteger.valueOf(value < 0 ? -(part >> zeros) : part >> zeros);
        this.digits = power < 0 ? size.multiply(BigInteger.valueOf(5).pow(-power)) : size.shiftLeft(power);
        this.scale = Math.max(-power, 0);
    }

    public BigDecimal(String text, MathContext context) {
        this(new BigDecimal(text).round(context));
    }

    public BigDecimal(double value, MathContext context) {
        this(new BigDecimal(value).round(context));
    }

    private BigDecimal(BigDecimal other) {
        this(other.digits, other.scale);
    }

    public static BigDecimal valueOf(long value) {
        return new BigDecimal(BigInteger.valueOf(value), 0);
    }

    public static BigDecimal valueOf(long digits, int scale) {
        return new BigDecimal(BigInteger.valueOf(digits), scale);
    }

    /** As many digits as it takes to tell the number from its neighbours: 0.1 has one. */
    public static BigDecimal valueOf(double value) {
        return new BigDecimal(Double.toString(value));
    }

    private static BigInteger tens(int count) {
        return BigInteger.TEN.pow(count);
    }

    /** The digits with a scale that is not smaller than this one's. */
    private BigInteger at(int larger) {
        return larger == scale ? digits : digits.multiply(tens(larger - scale));
    }

    public BigDecimal add(BigDecimal other) {
        int larger = Math.max(scale, other.scale);
        return new BigDecimal(at(larger).add(other.at(larger)), larger);
    }

    public BigDecimal subtract(BigDecimal other) {
        int larger = Math.max(scale, other.scale);
        return new BigDecimal(at(larger).subtract(other.at(larger)), larger);
    }

    public BigDecimal multiply(BigDecimal other) {
        return new BigDecimal(digits.multiply(other.digits), scale + other.scale);
    }

    public BigDecimal add(BigDecimal other, MathContext context) {
        return add(other).round(context);
    }

    public BigDecimal subtract(BigDecimal other, MathContext context) {
        return subtract(other).round(context);
    }

    public BigDecimal multiply(BigDecimal other, MathContext context) {
        return multiply(other).round(context);
    }

    private static BigInteger quotient(BigInteger a, BigInteger b, RoundingMode mode) {
        BigInteger whole = a.divide(b);
        BigInteger rest = a.remainder(b);
        if (rest.signum() == 0) {
            return whole;
        }
        int sign = a.signum() * b.signum();
        int half = rest.abs().shiftLeft(1).compareTo(b.abs());
        boolean further = switch (mode) {
            case UP -> true;
            case DOWN -> false;
            case CEILING -> sign > 0;
            case FLOOR -> sign < 0;
            case HALF_UP -> half >= 0;
            case HALF_DOWN -> half > 0;
            case HALF_EVEN -> half > 0 || half == 0 && whole.testBit(0);
            case UNNECESSARY -> throw new ArithmeticException("Rounding necessary");
        };
        return further ? whole.add(BigInteger.valueOf(sign)) : whole;
    }

    public BigDecimal divide(BigDecimal other, int places, RoundingMode mode) {
        if (other.digits.signum() == 0) {
            throw new ArithmeticException("/ by zero");
        }
        int more = places + other.scale - scale;
        BigInteger a = more > 0 ? digits.multiply(tens(more)) : digits;
        BigInteger b = more < 0 ? other.digits.multiply(tens(-more)) : other.digits;
        return new BigDecimal(quotient(a, b, mode), places);
    }

    public BigDecimal divide(BigDecimal other, RoundingMode mode) {
        return divide(other, scale, mode);
    }

    public BigDecimal divide(BigDecimal other, int places, int mode) {
        return divide(other, places, RoundingMode.values()[mode]);
    }

    public BigDecimal divide(BigDecimal other, int mode) {
        return divide(other, scale, RoundingMode.values()[mode]);
    }

    /** The whole result, if it ends. */
    public BigDecimal divide(BigDecimal other) {
        if (other.digits.signum() == 0) {
            throw new ArithmeticException(digits.signum() == 0 ? "Division undefined" : "Division by zero");
        }
        int places = scale - other.scale;
        if (digits.signum() == 0) {
            return new BigDecimal(BigInteger.ZERO, places);
        }
        BigInteger common = digits.gcd(other.digits);
        BigInteger a = digits.divide(common);
        BigInteger b = other.digits.divide(common);
        int more = 0;
        while (a.remainder(b).signum() != 0) {
            BigInteger next = a.multiply(BigInteger.TEN);
            BigInteger shared = next.gcd(b);
            if (shared.equals(BigInteger.ONE)) {
                throw new ArithmeticException("Non-terminating decimal expansion; no exact representable decimal result.");
            }
            a = next.divide(shared);
            b = b.divide(shared);
            more++;
        }
        return new BigDecimal(a.divide(b), places + more);
    }

    public BigDecimal divide(BigDecimal other, MathContext context) {
        if (context.getPrecision() == 0) {
            return divide(other);
        }
        if (other.digits.signum() == 0) {
            throw new ArithmeticException(digits.signum() == 0 ? "Division undefined" : "Division by zero");
        }
        int least = scale - other.scale;
        if (digits.signum() == 0) {
            return new BigDecimal(BigInteger.ZERO, least);
        }
        // With one more digit than is kept, or with two.
        int places = least + context.getPrecision() + other.precision() - precision() + 1;
        BigDecimal more = divide(other, places, RoundingMode.DOWN);
        if (more.multiply(other).compareTo(this) == 0) {
            BigDecimal kept = more.round(context);
            return kept.compareTo(more) == 0 ? kept.stripped(least) : kept;
        }
        // Something comes after these digits: another one says so.
        BigInteger longer = more.digits.multiply(BigInteger.TEN).add(BigInteger.valueOf(signum() * other.signum()));
        return new BigDecimal(longer, places + 1).round(context);
    }

    public BigDecimal divideToIntegralValue(BigDecimal other) {
        if (other.digits.signum() == 0) {
            throw new ArithmeticException(digits.signum() == 0 ? "Division undefined" : "Division by zero");
        }
        int least = scale - other.scale;
        BigDecimal whole = divide(other, 0, RoundingMode.DOWN);
        if (whole.digits.signum() == 0) {
            return new BigDecimal(BigInteger.ZERO, least);
        }
        return least > 0 ? whole.setScale(least) : whole.stripped(least);
    }

    public BigDecimal remainder(BigDecimal other) {
        return subtract(divideToIntegralValue(other).multiply(other));
    }

    public BigDecimal[] divideAndRemainder(BigDecimal other) {
        BigDecimal whole = divideToIntegralValue(other);
        return new BigDecimal[] {whole, subtract(whole.multiply(other))};
    }

    public BigDecimal pow(int times) {
        if (times < 0 || times > 999999999) {
            throw new ArithmeticException("Invalid operation");
        }
        return new BigDecimal(digits.pow(times), scale * times);
    }

    public BigDecimal pow(int times, MathContext context) {
        if (context.getPrecision() == 0) {
            return pow(times);
        }
        int length = String.valueOf(Math.abs(times)).length();
        if (times < -999999999 || times > 999999999 || length > context.getPrecision()) {
            throw new ArithmeticException("Invalid operation");
        }
        if (times == 0) {
            return ONE;
        }
        MathContext more = new MathContext(context.getPrecision() + length + 1, context.getRoundingMode());
        BigDecimal out = ONE;
        for (int bit = Integer.highestOneBit(Math.abs(times)); bit > 0; bit >>= 1) {
            out = out.multiply(out, more);
            if ((Math.abs(times) & bit) != 0) {
                out = out.multiply(this, more);
            }
        }
        return (times < 0 ? ONE.divide(out, more) : out).round(context);
    }

    public BigDecimal sqrt(MathContext context) {
        if (digits.signum() < 0) {
            throw new ArithmeticException("Attempted square root of negative BigDecimal");
        }
        int least = scale / 2;
        if (digits.signum() == 0) {
            return new BigDecimal(BigInteger.ZERO, least);
        }
        int kept = context.getPrecision() == 0 ? precision() / 2 + 1 : context.getPrecision();
        int places = Math.max(kept - (precision() - scale) / 2 + 1, least);
        BigInteger square = setScale(2 * places, RoundingMode.DOWN).digits;
        BigInteger root = square.sqrt();
        BigDecimal found = new BigDecimal(root, places);
        if (found.multiply(found).compareTo(this) == 0) {
            return found.round(context).stripped(least);
        }
        if (context.getPrecision() == 0 || context.getRoundingMode() == RoundingMode.UNNECESSARY) {
            throw new ArithmeticException("Computed square root not exact.");
        }
        BigDecimal longer = new BigDecimal(root.multiply(BigInteger.TEN).add(BigInteger.ONE), places + 1);
        return longer.round(context).stripped(least);
    }

    public BigDecimal negate() {
        return new BigDecimal(digits.negate(), scale);
    }

    public BigDecimal abs() {
        return new BigDecimal(digits.abs(), scale);
    }

    public BigDecimal plus() {
        return this;
    }

    public int signum() {
        return digits.signum();
    }

    public int scale() {
        return scale;
    }

    public BigInteger unscaledValue() {
        return digits;
    }

    public int precision() {
        return digits.abs().toString().length();
    }

    public BigDecimal setScale(int places, RoundingMode mode) {
        if (places >= scale) {
            return new BigDecimal(at(places), places);
        }
        return new BigDecimal(quotient(digits, tens(scale - places), mode), places);
    }

    public BigDecimal setScale(int places) {
        return setScale(places, RoundingMode.UNNECESSARY);
    }

    public BigDecimal setScale(int places, int mode) {
        return setScale(places, RoundingMode.values()[mode]);
    }

    public BigDecimal round(MathContext context) {
        BigDecimal out = this;
        int more = precision() - context.getPrecision();
        // 999.7 with three digits is 1.00E+3: it gets one more on the way.
        while (more > 0 && context.getPrecision() > 0) {
            out = out.setScale(out.scale - more, context.getRoundingMode());
            more = out.precision() - context.getPrecision();
        }
        return out;
    }

    /** Without zeros at its end, down to a scale. */
    private BigDecimal stripped(int least) {
        BigInteger left = digits;
        int places = scale;
        while (places > least && left.remainder(BigInteger.TEN).signum() == 0) {
            left = left.divide(BigInteger.TEN);
            places--;
        }
        return new BigDecimal(left, places);
    }

    public BigDecimal stripTrailingZeros() {
        return digits.signum() == 0 ? ZERO : stripped(Integer.MIN_VALUE);
    }

    public BigDecimal movePointLeft(int places) {
        BigDecimal moved = new BigDecimal(digits, scale + places);
        return moved.scale < 0 ? moved.setScale(0) : moved;
    }

    public BigDecimal movePointRight(int places) {
        return movePointLeft(-places);
    }

    public BigDecimal scaleByPowerOfTen(int power) {
        return new BigDecimal(digits, scale - power);
    }

    public BigDecimal min(BigDecimal other) {
        return compareTo(other) <= 0 ? this : other;
    }

    public BigDecimal max(BigDecimal other) {
        return compareTo(other) >= 0 ? this : other;
    }

    public BigInteger toBigInteger() {
        return setScale(0, RoundingMode.DOWN).digits;
    }

    public BigInteger toBigIntegerExact() {
        return setScale(0).digits;
    }

    public int intValue() {
        return toBigInteger().intValue();
    }

    public long longValue() {
        return toBigInteger().longValue();
    }

    public int intValueExact() {
        long value = longValueExact();
        if (value != (int) value) {
            throw new ArithmeticException("Overflow");
        }
        return (int) value;
    }

    public long longValueExact() {
        if (digits.signum() != 0 && precision() - (long) scale > 19) {
            throw new ArithmeticException("Overflow");
        }
        BigInteger whole = toBigIntegerExact();
        if (whole.bitLength() > 63) {
            throw new ArithmeticException("Overflow");
        }
        return whole.longValue();
    }

    public double doubleValue() {
        return Double.parseDouble(toString());
    }

    public float floatValue() {
        return Float.parseFloat(toString());
    }

    /** By size alone: 2.0 is as large as 2.00. */
    @Override
    public int compareTo(BigDecimal other) {
        int larger = Math.max(scale, other.scale);
        return at(larger).compareTo(other.at(larger));
    }

    /** With the scale: 2.0 is another number than 2.00. */
    @Override
    public boolean equals(Object other) {
        return other instanceof BigDecimal that && that.scale == scale && that.digits.equals(digits);
    }

    @Override
    public int hashCode() {
        return 31 * digits.hashCode() + scale;
    }

    /** Digits with a point so many places before their end. */
    private static String pointed(String sign, String text, int places) {
        String all = "0".repeat(Math.max(places + 1 - text.length(), 0)) + text;
        int point = all.length() - places;
        return sign + all.substring(0, point) + "." + all.substring(point);
    }

    public String toPlainString() {
        String sign = digits.signum() < 0 ? "-" : "";
        String text = digits.abs().toString();
        if (scale > 0) {
            return pointed(sign, text, scale);
        }
        return digits.signum() == 0 ? "0" : sign + text + "0".repeat(-scale);
    }

    @Override
    public String toString() {
        if (scale == 0) {
            return digits.toString();
        }
        String sign = digits.signum() < 0 ? "-" : "";
        String text = digits.abs().toString();
        int power = text.length() - 1 - scale;
        if (scale > 0 && power >= -6) {
            return pointed(sign, text, scale);
        }
        String first = text.length() == 1 ? text : text.charAt(0) + "." + text.substring(1);
        return sign + first + (power == 0 ? "" : power > 0 ? "E+" + power : "E" + power);
    }
}

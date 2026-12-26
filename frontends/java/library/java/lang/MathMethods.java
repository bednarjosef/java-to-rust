package library.java.lang;

/** Methods of {@code java.lang.Math}. */
public final class MathMethods {
    private MathMethods() {}

    /** How far the next number is. */
    public static double ulp(double number) {
        double size = Math.abs(number);
        return size == Double.MAX_VALUE ? size - Math.nextDown(size) : size == Double.POSITIVE_INFINITY ? size : Math.nextUp(size) - size;
    }

    public static float ulp(float number) {
        float size = Math.abs(number);
        return size == Float.MAX_VALUE ? size - Math.nextDown(size) : size == Float.POSITIVE_INFINITY ? size : Math.nextUp(size) - size;
    }

    public static int getExponent(double number) {
        return (int) (Double.doubleToLongBits(number) >>> 52 & 0x7ff) - 1023;
    }

    public static int getExponent(float number) {
        return (Float.floatToIntBits(number) >>> 23 & 0xff) - 127;
    }

    /** The number times two to the power. */
    public static double scalb(double number, int power) {
        double out = number;
        int left = Math.max(-2200, Math.min(power, 2200));
        while (left > 1023) {
            out *= Math.pow(2, 1023);
            left -= 1023;
        }
        // The last step goes over more bits than a number has: only it rounds.
        while (left < -1022) {
            out *= Math.pow(2, -969);
            left += 969;
        }
        return out * Math.pow(2, left);
    }

    public static double nextAfter(double from, double to) {
        return to > from ? Math.nextUp(from) : to < from ? Math.nextDown(from) : to == from ? to : Double.NaN;
    }

    public static int ceilMod(int number, int by) {
        return number - Math.ceilDiv(number, by) * by;
    }

    public static long ceilMod(long number, long by) {
        return number - Math.ceilDiv(number, by) * by;
    }

    public static long multiplyFull(int a, int b) {
        return (long) a * b;
    }

    public static int powExact(int number, int power) {
        if (power < 0) {
            throw new ArithmeticException("negative exponent");
        }
        int out = 1;
        int base = number;
        for (int left = power; left > 0; left /= 2) {
            if (left % 2 == 1) {
                out = Math.multiplyExact(out, base);
            }
            if (left > 1) {
                base = Math.multiplyExact(base, base);
            }
        }
        return out;
    }

    public static long powExact(long number, int power) {
        if (power < 0) {
            throw new ArithmeticException("negative exponent");
        }
        long out = 1;
        long base = number;
        for (int left = power; left > 0; left /= 2) {
            if (left % 2 == 1) {
                out = Math.multiplyExact(out, base);
            }
            if (left > 1) {
                base = Math.multiplyExact(base, base);
            }
        }
        return out;
    }

    public static int divideExact(int number, int by) {
        if (number == Integer.MIN_VALUE && by == -1) {
            throw new ArithmeticException("integer overflow");
        }
        return number / by;
    }

    public static long divideExact(long number, long by) {
        if (number == Long.MIN_VALUE && by == -1) {
            throw new ArithmeticException("long overflow");
        }
        return number / by;
    }

    public static int floorDivExact(int number, int by) {
        if (number == Integer.MIN_VALUE && by == -1) {
            throw new ArithmeticException("integer overflow");
        }
        return Math.floorDiv(number, by);
    }

    public static long floorDivExact(long number, long by) {
        if (number == Long.MIN_VALUE && by == -1) {
            throw new ArithmeticException("long overflow");
        }
        return Math.floorDiv(number, by);
    }

    /** What is left of the number after the multiple that is nearest to it, or, of two, the even one. */
    public static double IEEEremainder(double number, double by) {
        if (Double.isInfinite(number) || Double.isNaN(by)) {
            return Double.NaN;
        }
        double size = Math.abs(by);
        double left = Math.abs(size <= Double.MAX_VALUE / 2 ? number % (size * 2) : number);
        if (left > size - left) {
            left -= size;
            if (left >= size - left) {
                left -= size;
            }
        }
        return Math.copySign(1.0, number) * left;
    }

    public static int ceilMod(long number, int by) {
        return (int) ceilMod(number, (long) by);
    }

    public static int ceilDivExact(int number, int by) {
        if (number == Integer.MIN_VALUE && by == -1) {
            throw new ArithmeticException("integer overflow");
        }
        return Math.ceilDiv(number, by);
    }

    public static long ceilDivExact(long number, long by) {
        if (number == Long.MIN_VALUE && by == -1) {
            throw new ArithmeticException("long overflow");
        }
        return Math.ceilDiv(number, by);
    }

    /** The number times two to the power, which a {@code double} holds as it is before it is rounded. */
    public static float scalb(float number, int power) {
        return (float) (number * Math.pow(2, Math.max(-400, Math.min(power, 400))));
    }
}

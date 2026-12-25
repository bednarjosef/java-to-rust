import java.math.BigInteger;

/** Operations of big numbers beyond the four, and what fails about them. */
public class BigNumberBits {
    static String exact(BigInteger n) {
        try {
            return n.longValueExact() + " " + n.intValueExact();
        } catch (ArithmeticException e) {
            return n.bitLength() + " bits are too many";
        }
    }

    static String divided(BigInteger a, BigInteger b) {
        try {
            return a.divide(b) + " " + a.remainder(b) + " " + a.mod(b.abs());
        } catch (ArithmeticException e) {
            return "not by " + b;
        }
    }

    public static void main(String[] args) {
        BigInteger one = BigInteger.ONE;
        BigInteger big = one.shiftLeft(70).add(BigInteger.valueOf(5));
        System.out.println(big + " " + big.shiftRight(68) + " " + big.negate().shiftRight(69));
        System.out.println(big.gcd(BigInteger.valueOf(-21)) + " " + big.testBit(0) + " " + big.testBit(1) + " " + big.testBit(70));
        System.out.println(exact(BigInteger.valueOf(-7)) + ", " + exact(BigInteger.valueOf(1L << 40)) + ", " + exact(big));
        System.out.println(divided(big, BigInteger.valueOf(-1000)) + ", " + divided(big, BigInteger.ZERO));
        System.out.println(BigInteger.TWO.modPow(BigInteger.valueOf(100), BigInteger.valueOf(1_000_007)) + " " + big.sqrt());
        BigInteger low = BigInteger.valueOf(0b1100);
        BigInteger other = BigInteger.valueOf(0b1010);
        System.out.println(low.and(other) + " " + low.or(other) + " " + low.xor(other) + " " + low.not() + " " + low.negate().and(big));
        System.out.println(big.toString(16) + " " + big.negate().toString(2).length() + " " + new BigInteger("123").toString(36));
        long total = 0;
        for (BigInteger n = big; n.signum() > 0; n = n.shiftRight(8)) {
            total += n.and(BigInteger.valueOf(255)).longValueExact();
        }
        System.out.println(total);
    }
}

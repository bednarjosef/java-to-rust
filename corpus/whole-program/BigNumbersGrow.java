import java.math.BigInteger;
import java.util.List;

/** Big numbers that a loop changes again and again, and methods of a sum that has no name. */
public class BigNumbersGrow {
    private BigInteger total = BigInteger.ZERO;
    private final BigInteger[] sums = new BigInteger[4];

    void add(BigInteger value) {
        total = total.add(value);
        for (int i = 0; i < sums.length; i++) {
            sums[i] = (sums[i] == null ? BigInteger.ZERO : sums[i]).add(value.shiftRight(i));
        }
        sums[0] = sums[0].add(sums[1]);
        total = total.add(total);
    }

    static BigInteger factorial(int n) {
        BigInteger result = BigInteger.ONE;
        for (int i = 2; i <= n; i++) {
            result = result.multiply(BigInteger.valueOf(i));
        }
        return result;
    }

    static BigInteger power(BigInteger base, BigInteger exponent, BigInteger modulus) {
        BigInteger result = BigInteger.ONE;
        base = base.mod(modulus);
        while (exponent.signum() > 0) {
            if (exponent.testBit(0)) {
                result = base.multiply(result).mod(modulus);
            }
            base = base.multiply(base).mod(modulus);
            exponent = exponent.shiftRight(1);
        }
        return result;
    }

    static int digitSum(BigInteger number) {
        int sum = 0;
        while (number.signum() != 0) {
            sum += number.remainder(BigInteger.TEN).intValue();
            number = number.divide(BigInteger.TEN);
        }
        return sum;
    }

    public static void main(String[] args) {
        System.out.println(factorial(30) + " " + digitSum(factorial(30)));
        System.out.println(power(BigInteger.TWO, new BigInteger("123456789012345678901"), BigInteger.valueOf(1000003)));
        BigNumbersGrow grown = new BigNumbersGrow();
        for (BigInteger value : List.of(BigInteger.TEN, factorial(6), BigInteger.valueOf(-3))) {
            grown.add(value);
        }
        System.out.println(grown.total + " " + String.join(" ", grown.sums[0].toString(), grown.sums[3].toString()));
        BigInteger x = factorial(21);
        System.out.println(x.add(BigInteger.ONE).compareTo(x) + " " + x.add(BigInteger.ONE).pow(2) + " "
                + x.shiftLeft(3).negate().abs().bitLength() + " " + x.subtract(BigInteger.ONE).gcd(BigInteger.valueOf(23)));
    }
}

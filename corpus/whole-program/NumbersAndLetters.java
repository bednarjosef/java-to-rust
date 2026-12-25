import java.nio.charset.StandardCharsets;
import java.util.*;

// Numbers in other bases and without a sign, exact arithmetic, the bytes of a text, and letters
// that are given as numbers.
public class NumbersAndLetters {
    static int hash(byte[] data) {
        int h = 0x811c9dc5;
        for (byte b : data) {
            h ^= b & 0xff;
            h *= 16777619;
        }
        return h;
    }

    static String caesar(String text, int by) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < text.length(); i++) {
            int c = text.codePointAt(i);
            if (Character.isUpperCase(c)) {
                out.append((char) ('A' + (c - 'A' + by) % 26));
            } else if (Character.isLetter(c)) {
                out.append((char) ('a' + (c - 'a' + by) % 26));
            } else {
                out.appendCodePoint(c);
            }
        }
        return out.toString();
    }

    static int narrow(long n) {
        try {
            return Math.toIntExact(n);
        } catch (ArithmeticException e) {
            System.out.println(e.getMessage());
            return -1;
        }
    }

    static int parsed(String s) {
        try {
            return Integer.valueOf(s, 16);
        } catch (NumberFormatException e) {
            return -1;
        }
    }

    public static void main(String[] args) {
        int n = -300;
        System.out.println(Integer.toString(n, 7) + " " + Integer.toString(255, 2) + " " + Long.toString(123456789012L, 36));
        System.out.println(Integer.toOctalString(64) + " " + Integer.toUnsignedString(n) + " " + Integer.toUnsignedLong(n));
        System.out.println(Integer.compareUnsigned(n, 5) + " " + Integer.divideUnsigned(n, 10) + " " + Integer.remainderUnsigned(n, 10));
        System.out.println(Integer.reverse(1) + " " + Integer.reverseBytes(1) + " " + Integer.lowestOneBit(40) + " "
                + Integer.highestOneBit(40) + " " + Long.highestOneBit(5000000000L));
        System.out.println(Long.parseLong("ff", 16) + " " + Integer.valueOf("12") + " " + parsed("7f") + " " + parsed("zz"));
        System.out.println(Byte.parseByte("12") + " " + Short.parseShort("-7") + " " + Float.parseFloat("1.5") + " " + Double.valueOf("2.25"));
        System.out.println(narrow(12L) + " " + narrow(1L << 40));
        System.out.println(Math.negateExact(5) + " " + Math.incrementExact(6) + " " + Math.decrementExact(7L));
        System.out.println(Double.isFinite(1.0 / 0) + " " + Math.copySign(2.0, -1.0) + " " + Math.fma(2.0, 3.0, 1.0));
        System.out.printf("%.4f %.4f %.4f%n", Math.sinh(1), Math.log1p(0.5), Math.expm1(0.5));
        System.out.println(hash("hello".getBytes()) + " " + hash("wörld".getBytes(StandardCharsets.UTF_8)));
        byte[] back = "back again".getBytes(StandardCharsets.UTF_8);
        System.out.println(back.length + " " + new String(back, StandardCharsets.UTF_8));
        System.out.println(caesar("Hello, World", 3));
        System.out.println(Character.digit('f', 16) + " " + Character.digit('z', 10) + " " + Character.forDigit(11, 16));
        System.out.println("Mixed".toUpperCase(Locale.ROOT) + String.format(Locale.US, " %d %.2f", 3, 1.5));
        System.out.println("[" + "  both ".stripLeading() + "][" + "  both ".stripTrailing() + "]");
        System.out.println("a-b-c".replaceFirst("-", "+") + " " + "Apple".compareToIgnoreCase("aPPLE"));
        int digits = "a1b22".codePoints().filter(Character::isDigit).map(c -> c - '0').sum();
        System.out.println(digits);
    }
}

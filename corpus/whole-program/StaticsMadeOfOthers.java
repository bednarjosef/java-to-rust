import java.math.BigInteger;
import java.util.List;
import java.util.ListIterator;
import java.util.ArrayList;
import java.util.Random;

/** Tables that are made of other tables, and other statics that need a value before they get it. */
public class StaticsMadeOfOthers {
    private static final int[][] EVEN = {{0, 2, 4}, {6, 8, 10}};
    private static final int[][] ODD = {{1, 3, 5}, {7, 9, 11}};
    private static final int[][][] BOTH = {EVEN, ODD};
    private static final int[][] STAIRS = {{1}, {1, 2}, {1, 2, 3}};
    private static final int[][][] ALL = {STAIRS, ODD};
    private static final int[][] GIVEN = {{5, 6}, {7, 8}};
    private static final Random RANDOM;

    static {
        long seed = 40;
        RANDOM = new Random(seed + 2);
    }

    static int sum(int[][] table) {
        int sum = 0;
        for (int[] row : table) {
            for (int number : row) {
                sum += number;
            }
        }
        return sum;
    }

    /** What is given is not changed when the copy of it is. */
    static String flipped(String bits) {
        StringBuilder ones = new StringBuilder();
        for (char bit : bits.toCharArray()) {
            ones.append(bit == '0' ? '1' : '0');
        }
        StringBuilder twos = new StringBuilder(ones);
        boolean carry = true;
        for (int i = ones.length() - 1; i >= 0 && carry; i--) {
            twos.setCharAt(i, ones.charAt(i) == '1' ? '0' : '1');
            carry = ones.charAt(i) == '1';
        }
        return ones + " " + twos;
    }

    static BigInteger multiple(BigInteger a, BigInteger b) {
        if (a.signum() == 0 || b.signum() == 0) {
            return BigInteger.ZERO;
        }
        return a.multiply(b).abs().divide(a.gcd(b));
    }

    static void put(List<Integer> list, List<Integer> from) {
        ListIterator<Integer> it = list.listIterator();
        for (Integer element : from) {
            it.next();
            it.set(element);
        }
    }

    public static void main(String[] args) {
        for (int i = 0; i < 2; i++) {
            System.out.println(BOTH[i][1][2] + " " + BOTH[i].length + " " + ALL[i][2 - i].length);
        }
        System.out.println(sum(GIVEN) + " " + sum(new int[][] {{args.length}, {2, 3}}));
        System.out.println(flipped("0110") + " " + flipped("111"));
        System.out.println(multiple(BigInteger.valueOf(12), new BigInteger("-18")));
        List<Integer> list = new ArrayList<>(List.of(1, 2, 3));
        put(list, List.of(3, 5));
        System.out.println(list + " " + RANDOM.nextInt(100));
    }
}

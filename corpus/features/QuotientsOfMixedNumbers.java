/** Rounded quotients of a long and an int. */
public class QuotientsOfMixedNumbers {
    static void show(long big, int by) {
        System.out.println(Math.floorDiv(big, by) + " " + Math.floorMod(big, by) + " " + Math.ceilDiv(big, by) + " " + Math.ceilMod(big, by) + " " + Math.multiplyExact(big / 9, by) + " " + Math.max(big, by));
        int r = Math.floorMod(big, by);
        long q = Math.floorDiv(big, by);
        System.out.println(r + q);
    }
    public static void main(String[] args) {
        show(12345678901L, 7);
        show(-12345678901L, 7);
        show(5, -3);
        show(Long.MIN_VALUE, 2);
        for (int i = 1; i < 4; i++) {
            System.out.println(Math.floorMod(100L * i, i) + Math.ceilDiv(100L * i, i + 1));
        }
    }
}

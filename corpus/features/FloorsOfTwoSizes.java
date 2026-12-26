// Math.floorMod and Math.floorDiv of an int, a long, and one of each, with negative values on both sides.
public class FloorsOfTwoSizes {
    static int slot(long key, int[] table) {
        return Math.floorMod(key, table.length);
    }

    static int around(int i, int n) {
        return Math.floorMod(i, n);
    }

    public static void main(String[] args) {
        int n = args.length + 7;
        int[] table = new int[n];
        System.out.println(Math.floorMod(-1, n) + " " + Math.floorMod(-123_456, n) + " " + Math.floorDiv(-1, n));
        System.out.println(around(-3, 5) + " " + around(-3, -5) + " " + around(3, -5) + " " + around(8, 5));
        System.out.println(Math.floorMod(-5L, n) + " " + Math.floorMod(-5L, 3) + " " + Math.floorDiv(-5L, n));
        System.out.println(slot(-10_000_000_000L, table) + " " + slot(10_000_000_000L, table));
        System.out.println(Math.floorMod(-5L, (long) n) + " " + Math.floorDiv(-123_456_789_012L, n));
        long a = -9;
        int b = 4;
        a = Math.floorMod(a, b) + Math.floorDiv(a, b);
        System.out.println(a + " " + Math.floorMod(7L, -n));
    }
}

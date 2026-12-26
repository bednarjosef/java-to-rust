/** Tables whose size is a power of two: any number, cut down by one less than the size, has a place. */
public class CutDownToTheTable {
    private int[] keys = new int[4];
    private boolean[] used = new boolean[4];
    private int many;

    private int placeOf(int key) {
        int mask = keys.length - 1;
        int at = (key ^ key >>> 7) & mask;
        while (used[at] && keys[at] != key) {
            at = at + 1 & mask;
        }
        return at;
    }

    boolean add(int key) {
        if (many * 2 >= keys.length) {
            int[] before = keys;
            boolean[] there = used;
            keys = new int[before.length * 2];
            used = new boolean[before.length * 2];
            for (int i = 0; i < before.length; i++) {
                if (there[i]) {
                    int at = placeOf(before[i]);
                    keys[at] = before[i];
                    used[at] = true;
                }
            }
        }
        int at = placeOf(key);
        if (used[at]) {
            return false;
        }
        used[at] = true;
        keys[at] = key;
        many++;
        return true;
    }

    boolean has(int key) {
        return used[placeOf(key)];
    }

    /** A table around which positions go without an end. */
    static class Ring {
        private final long[] cells;
        private final int mask;
        private int next;

        Ring(int bits) {
            cells = new long[1 << bits];
            mask = cells.length - 1;
        }

        void put(long value) {
            cells[next++ & mask] = value;
        }

        long before(int steps) {
            return cells[next - 1 - steps & mask];
        }
    }

    /** One less than a size that is no mask everywhere. */
    static String last(int[] of, int hash) {
        int mask = of.length - 1;
        return mask + ":" + (hash & mask);
    }

    public static void main(String[] args) {
        CutDownToTheTable table = new CutDownToTheTable();
        int[] some = {0, -1, 1, 8, 16, Integer.MIN_VALUE, Integer.MAX_VALUE, -1, 8, 1024, -77, 3};
        for (int key : some) {
            System.out.print(table.add(key) + " ");
        }
        System.out.println(table.many + " in " + table.keys.length);
        System.out.println(table.has(-77) + " " + table.has(-78) + " " + table.has(Integer.MIN_VALUE) + " " + table.has(2));
        Ring ring = new Ring(3);
        System.out.println(ring.before(0));
        for (long i = 1; i <= 20; i++) {
            ring.put(i * i);
        }
        System.out.println(ring.before(0) + " " + ring.before(1) + " " + ring.before(7) + " " + ring.before(8));
        Ring one = new Ring(0);
        one.put(5);
        one.put(6);
        System.out.println(one.before(0) + " " + one.before(3));
        System.out.println(last(new int[0], -5) + " " + last(new int[1], 9) + " " + last(new int[8], -3));
    }
}

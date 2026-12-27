import java.util.Arrays;

/** Buckets start as one array without elements and get their own as they fill. */
public class BucketsOfTheirOwn {
    private static final int[] NOTHING = new int[0];
    private static final int WIDE = 4;

    private final int[][] buckets;
    private final int[] sizes = new int[WIDE];
    private final boolean[] marks = new boolean[64];
    private int looks;

    BucketsOfTheirOwn() {
        this.buckets = new int[WIDE][];
        Arrays.fill(buckets, NOTHING);
    }

    void insert(int value) {
        int at = value % WIDE;
        int size = sizes[at];
        if (size == buckets[at].length) {
            buckets[at] = Arrays.copyOf(buckets[at], Math.max(2, 2 * size));
        }
        buckets[at][size] = value;
        sizes[at] = size + 1;
    }

    private boolean mark(int value) {
        looks++;
        boolean before = marks[value];
        marks[value] = true;
        return !before;
    }

    int sum(int from, int to) {
        int sum = 0;
        for (int at = from; at <= to; at++) {
            int[] values = buckets[at];
            for (int i = 0; i < sizes[at]; i++) {
                if (mark(values[i])) {
                    sum += values[i];
                }
            }
        }
        return sum;
    }

    public static void main(String[] args) {
        BucketsOfTheirOwn all = new BucketsOfTheirOwn();
        for (int i = 1; i < 40; i += 3) {
            all.insert(i);
        }
        all.insert(1);
        System.out.println(all.sum(0, 1) + " " + all.sum(0, 3) + " " + all.looks);
        System.out.println(Arrays.toString(all.sizes) + " " + all.buckets[2].length);
        System.out.println(all.buckets.length);
    }
}

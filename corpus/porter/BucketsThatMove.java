import java.util.Arrays;

/** A row that was looked up goes on as it is, though another one takes its place meanwhile. */
public class BucketsThatMove {
    private final int[][] rows = new int[3][];

    private BucketsThatMove() {
        Arrays.fill(rows, new int[0]);
        for (int i = 0; i < rows.length; i++) {
            rows[i] = new int[] {i + 1, 10 * i};
        }
    }

    private int moved(int at) {
        int[] row = rows[at];
        int sum = 0;
        for (int i = 0; i < row.length; i++) {
            sum += row[i];
            swap(at);
            row[i]++;
        }
        return sum;
    }

    private void swap(int at) {
        int[] first = rows[at];
        rows[at] = rows[(at + 1) % rows.length];
        rows[(at + 1) % rows.length] = first;
    }

    public static void main(String[] args) {
        BucketsThatMove all = new BucketsThatMove();
        System.out.println(all.moved(0) + " " + all.moved(1) + " " + all.moved(1));
        System.out.println(Arrays.deepToString(all.rows));
    }
}

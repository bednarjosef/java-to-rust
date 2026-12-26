import java.util.ArrayList;
import java.util.List;

/** Loops that count two things, or say how far they go where they begin, and parts of arrays. */
public class LoopsOfTwoCounters {
    static class Entry {
        int ticks;
        Entry(int ticks) { this.ticks = ticks; }
    }
    static class Holder {
        final List<Integer> pending = new ArrayList<>();
        final Entry[] entries = new Entry[5];
    }
    static void tick(Holder holder) {
        for (int i = 0, n = holder.pending.size(); i < n; i++) {
            holder.entries[holder.pending.get(i)].ticks--;
        }
    }
    static int[] flat(List<int[]> rows, int width) {
        int height = rows.size();
        int[] values = new int[width * height];
        for (int row = 0; row < height; row++) {
            System.arraycopy(rows.get(row), 0, values, row * width, width);
        }
        return values;
    }
    static int sum(int[] a, int[] b) {
        int s = 0;
        for (int i = 0, j = b.length - 1; i < a.length && j >= 0; i++, j--) {
            s += a[i] * b[j];
        }
        return s;
    }
    public static void main(String[] args) {
        Holder h = new Holder();
        for (int i = 0; i < 5; i++) h.entries[i] = new Entry(i * 3);
        h.pending.add(2);
        h.pending.add(4);
        tick(h);
        tick(h);
        for (Entry e : h.entries) System.out.println(e.ticks);
        List<int[]> rows = new ArrayList<>();
        rows.add(new int[] {1, 2, 3});
        rows.add(new int[] {4, 5, 6});
        int[] v = flat(rows, 3);
        for (int x : v) System.out.print(x + " ");
        System.out.println();
        System.out.println(sum(v, new int[] {7, 8, 9}));
    }
}

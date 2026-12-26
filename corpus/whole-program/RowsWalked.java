import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

public class RowsWalked {
    static class Range implements Iterable<Integer> {
        final int from;
        final int to;

        Range(int from, int to) {
            this.from = from;
            this.to = to;
        }

        @Override
        public Iterator<Integer> iterator() {
            return new Iterator<>() {
                int next = from;

                @Override
                public boolean hasNext() {
                    return next < to;
                }

                @Override
                public Integer next() {
                    return next++;
                }
            };
        }
    }

    static abstract class Reducer {
        abstract int reduce(int a, int b);

        int scan(Iterable<? extends Integer> nodes, int start) {
            int r = start;
            if (nodes != null) {
                for (Integer n : nodes) {
                    r = reduce(r, n);
                }
            }
            return r;
        }

        int all(List<? extends List<? extends Integer>> rows) {
            int r = 0;
            for (Iterable<? extends Integer> row : rows) {
                r = scan(row, r);
            }
            return r;
        }
    }

    static class Sum extends Reducer {
        @Override
        int reduce(int a, int b) {
            return a + b;
        }
    }

    static class Most extends Reducer {
        @Override
        int reduce(int a, int b) {
            return Math.max(a, b);
        }

        @Override
        int scan(Iterable<? extends Integer> nodes, int start) {
            int r = super.scan(nodes, start);
            System.out.println("most " + r);
            return r;
        }
    }

    public static void main(String[] args) {
        List<List<Integer>> rows = new ArrayList<>();
        rows.add(List.of(3, 1));
        rows.add(new ArrayList<>(List.of(4, 1, 5)));
        for (Reducer r : List.of(new Sum(), new Most())) {
            System.out.println(r.all(rows) + " " + r.scan(new Range(2, 6), 1) + " " + r.scan(null, 7));
        }
    }
}

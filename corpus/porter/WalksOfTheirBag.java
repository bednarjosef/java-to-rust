import java.util.*;

public class WalksOfTheirBag {
    static class Ring implements Iterable<Integer> {
        private final int[] cells;
        private int first;
        private int count;
        private int changes;

        Ring(int size) { cells = new int[size]; }

        void add(int x) {
            if (count == cells.length) { first = (first + 1) % cells.length; count--; }
            cells[(first + count) % cells.length] = x;
            count++;
            changes++;
        }

        Walk walk() { return new Walk(); }
        public Iterator<Integer> iterator() { return new Walk(); }

        class Walk implements Iterator<Integer> {
            private int at;
            private final int began = changes;

            public boolean hasNext() { return at < count; }

            public Integer next() {
                if (began != changes) throw new ConcurrentModificationException("changed");
                return cells[(first + at++) % cells.length];
            }

            int left() { return count - at; }
        }
    }

    public static void main(String[] args) {
        Ring ring = new Ring(4);
        for (int i = 1; i <= 6; i++) ring.add(i * i);
        int sum = 0;
        for (int x : ring) sum += x;
        System.out.println(sum);
        Ring.Walk w = ring.walk();
        while (w.hasNext()) {
            int x = w.next();
            System.out.println(x + " and " + w.left() + " left");
        }
        Ring other = new Ring(2);
        other.add(3);
        Ring.Walk a = other.walk();
        Ring.Walk b = ring.walk();
        System.out.println(a.next() + b.next() + " " + a.hasNext() + " " + b.left());
        ring.add(1);
        try {
            b.next();
        } catch (ConcurrentModificationException e) {
            System.out.println("it " + e.getMessage());
        }
    }
}

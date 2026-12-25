import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

/** A class that hands on the iterator of its list, wrapped so that nothing can be removed. */
public class HandedOnIterators {
    static class Buffer {
        final char[] held = new char[8];
        final StringBuilder out = new StringBuilder();
        int fill;

        void write(String s, int off, int len) {
            if (fill > held.length - len) {
                flush();
                if (len > held.length) {
                    out.append(s, off, off + len);
                    return;
                }
            }
            s.getChars(off, off + len, held, fill);
            fill += len;
        }

        void flush() {
            out.append(held, 0, fill).append('|');
            fill = 0;
        }
    }

    static class Bag implements Iterable<String> {
        final List<String> items = new ArrayList<>();

        @Override
        public Iterator<String> iterator() {
            final Iterator<String> inner = items.iterator();
            return new Iterator<String>() {
                public boolean hasNext() {
                    return inner.hasNext();
                }

                public String next() {
                    return inner.next();
                }

                public void remove() {
                    throw new UnsupportedOperationException();
                }
            };
        }
    }

    public static void main(String[] args) {
        Buffer b = new Buffer();
        b.write("hello", 0, 5);
        b.write("a world", 2, 5);
        b.write("something long", 1, 9);
        b.write("ok", 0, 2);
        b.flush();
        System.out.println(b.out);
        Bag bag = new Bag();
        bag.items.addAll(List.of("x", "y", "z"));
        int n = 0;
        for (String s : bag) {
            System.out.print(s + n++ + " ");
        }
        Iterator<String> it = bag.iterator();
        it.next();
        while (it.hasNext()) {
            System.out.print(it.next());
        }
        System.out.println();
    }
}

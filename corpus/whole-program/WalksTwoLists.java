import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

/** Iterators of the program's own, over what the library's iterators give. */
public class WalksTwoLists {
    record Member(String name, int value) {}

    static class Table implements Iterable<Member> {
        final List<String> names = new ArrayList<>();
        final List<Integer> values = new ArrayList<>();

        Table add(String name, int value) {
            names.add(name);
            values.add(value);
            return this;
        }

        @Override
        public Iterator<Member> iterator() {
            final Iterator<String> eachName = names.iterator();
            final Iterator<Integer> eachValue = values.iterator();
            return new Iterator<Member>() {
                public boolean hasNext() {
                    return eachName.hasNext();
                }

                public Member next() {
                    String name = eachName.next();
                    int value = eachValue.next();
                    return new Member(name, value);
                }

                public void remove() {
                    throw new UnsupportedOperationException();
                }
            };
        }
    }

    static class Row implements Iterable<Integer> {
        final List<Integer> cells = new ArrayList<>(List.of(3, 1, 2));

        @Override
        public Iterator<Integer> iterator() {
            final Iterator<Integer> inner = cells.iterator();
            return new Iterator<Integer>() {
                public boolean hasNext() {
                    return inner.hasNext();
                }

                public Integer next() {
                    return inner.next();
                }
            };
        }
    }

    static StringBuilder buffer;

    static String shout(String s) {
        if (buffer == null) {
            buffer = new StringBuilder();
        } else {
            buffer.setLength(0);
        }
        buffer.append(s).append('!');
        return buffer.toString();
    }

    static int total(Iterable<Integer> all) {
        int t = 0;
        for (int i : all) {
            t = t * 10 + i;
        }
        return t;
    }

    public static void main(String[] args) {
        Table t = new Table().add("a", 1).add("b", 2).add("c", 3);
        for (Member m : t) {
            System.out.print(m.name() + m.value() + " ");
        }
        Iterator<Member> it = t.iterator();
        it.next();
        System.out.println(it.next() + " " + it.hasNext());
        System.out.println(total(new Row()));
        Row row = new Row();
        Iterator<Integer> cells = row.cells.iterator();
        int n = 0;
        while (cells.hasNext()) {
            if (cells.next() == 1) {
                cells.remove();
            } else {
                n++;
            }
        }
        System.out.println(row.cells + " " + n + shout("x") + shout("y"));
    }
}

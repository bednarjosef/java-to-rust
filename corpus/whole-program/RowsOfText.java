import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.NoSuchElementException;
import java.util.Spliterator;
import java.util.Spliterators;
import java.util.stream.Collectors;
import java.util.stream.Stream;
import java.util.stream.StreamSupport;

public class RowsOfText implements Iterable<RowsOfText.Row> {
    static final class Row {
        final long number;
        final String[] values;

        Row(long number, String[] values) {
            this.number = number;
            this.values = values;
        }

        String get(int i) {
            return values[i];
        }
    }

    private final class RowIterator implements Iterator<Row> {
        private Row current;

        private Row nextRow() {
            return RowsOfText.this.nextRow();
        }

        @Override
        public boolean hasNext() {
            if (closed) {
                return false;
            }
            if (current == null) {
                current = nextRow();
            }
            return current != null;
        }

        @Override
        public Row next() {
            if (closed) {
                throw new NoSuchElementException("the rows are closed");
            }
            Row next = current;
            current = null;
            if (next == null) {
                next = nextRow();
                if (next == null) {
                    throw new NoSuchElementException("no more rows");
                }
            }
            return next;
        }
    }

    private final String text;
    private final RowIterator rowIterator = new RowIterator();
    private int at;
    private long count;
    private boolean closed;

    RowsOfText(String text) {
        this.text = text;
    }

    long count() {
        return count;
    }

    void close() {
        closed = true;
    }

    Row nextRow() {
        if (at >= text.length()) {
            return null;
        }
        int end = text.indexOf('\n', at);
        if (end < 0) {
            end = text.length();
        }
        String line = text.substring(at, end);
        at = end + 1;
        count++;
        return new Row(count, line.split(","));
    }

    @Override
    public Iterator<Row> iterator() {
        return rowIterator;
    }

    Stream<Row> stream() {
        return StreamSupport.stream(Spliterators.spliteratorUnknownSize(iterator(), Spliterator.ORDERED), false);
    }

    List<Row> all() {
        return stream().collect(Collectors.toList());
    }

    static List<String> first(RowsOfText rows) {
        List<String> out = new ArrayList<>();
        for (Row r : rows.all()) {
            out.add(r.get(0));
        }
        return out;
    }

    public static void main(String[] args) {
        RowsOfText rows = new RowsOfText("a,1\nb,2\nc,3");
        for (Row r : rows) {
            System.out.println(r.number + " " + r.get(1) + " of " + rows.count());
            if (r.get(0).equals("b")) {
                break;
            }
        }
        System.out.println(first(rows));
        System.out.println(first(new RowsOfText("x,y\nz")));
        RowsOfText closed = new RowsOfText("p\nq");
        closed.close();
        System.out.println(closed.iterator().hasNext());
    }
}

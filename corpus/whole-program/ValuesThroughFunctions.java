import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

public class ValuesThroughFunctions {
    static final class Broken extends Exception {
        Broken(String message) {
            super(message);
        }
    }

    interface Taker<T> {
        void accept(T value) throws Broken;
    }

    static final class Table {
        private final StringBuilder out = new StringBuilder();
        private boolean fresh = true;

        private final class Row implements Taker<Object> {
            private int empty;

            @Override
            public void accept(Object value) throws Broken {
                if (fresh) {
                    empty = first(value, empty);
                } else {
                    cell(value, ",");
                }
            }
        }

        private int first(Object value, int empty) throws Broken {
            fresh = false;
            cell(value, "");
            return String.valueOf(value).isEmpty() ? empty + 1 : empty;
        }

        private void cell(Object value, String before) throws Broken {
            if (value instanceof Boolean) {
                throw new Broken("no place for " + value);
            }
            out.append(before).append(value instanceof String ? "'" + value + "'" : value);
        }

        void row(Object... values) throws Broken {
            for (Object value : values) {
                cell(value, " ");
            }
            out.append('\n');
        }

        void row(Iterable<?> values) {
            Row row = new Row();
            if (values != null) {
                values.spliterator().forEachRemaining(value -> {
                    try {
                        row.accept(value);
                    } catch (Broken e) {
                        throw new IllegalStateException(e);
                    }
                });
            }
            out.append(" #").append(row.empty).append('\n');
            fresh = true;
        }
    }

    public static void main(String[] args) throws Broken {
        Table t = new Table();
        t.row("plain", 42, 2.5, null);
        t.row(Arrays.asList("", " b ", "c"));
        System.out.print(t.out);
    }
}

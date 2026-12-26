import java.util.List;

public class WrittenInto {
    static final class Style {
        final char comma;
        final boolean trim;

        Style(char comma, boolean trim) {
            this.comma = comma;
            this.trim = trim;
        }

        void put(Object value, Appendable out, boolean first) throws java.io.IOException {
            if (!first) {
                out.append(comma);
            }
            String text = String.valueOf(value);
            out.append(trim ? text.trim() : text);
        }
    }

    static final class Printer implements AutoCloseable {
        private final Appendable out;
        private final Style style;
        private boolean first = true;
        private int rows;

        Printer(Appendable out, Style style) {
            this.out = out;
            this.style = style;
        }

        void print(Object value) throws java.io.IOException {
            style.put(value, out, first);
            first = false;
        }

        void row(Object... values) throws java.io.IOException {
            for (Object v : values) {
                print(v);
            }
            line();
        }

        void line() throws java.io.IOException {
            out.append('\n');
            first = true;
            rows++;
        }

        @Override
        public void close() throws java.io.IOException {
            out.append("# ").append(String.valueOf(rows)).append('\n');
        }
    }

    static void write(String name, Style style) throws java.io.IOException {
        StringBuilder out = new StringBuilder();
        try (Printer p = new Printer(out, style)) {
            p.row("a", 1, " c ");
            p.print("x");
            p.line();
        }
        System.out.println(name);
        System.out.print(out.toString().replace("\t", "|"));
    }

    static int named(Style style) throws java.io.IOException {
        StringBuilder out = new StringBuilder("rows: ");
        Printer p = new Printer(out, style);
        try (p) {
            p.row(2.5, 'c');
        }
        return out.length();
    }

    public static void main(String[] args) throws java.io.IOException {
        write("tabs", new Style('\t', false));
        write("commas", new Style(',', true));
        System.out.println(named(new Style(';', false)));
    }
}

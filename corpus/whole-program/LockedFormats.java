import java.util.ArrayList;
import java.util.List;

/** Formats that are made from each other, and that lock an object of their own while they write. */
public class LockedFormats {
    static final class Format {
        static final Format PLAIN = new Format(',', null);
        static final Format TABS = PLAIN.withDelimiter('\t');

        private final char delimiter;
        private final String nothing;
        private Object writeLock = new Object();

        Format(char delimiter, String nothing) {
            this.delimiter = delimiter;
            this.nothing = nothing;
        }

        Format withDelimiter(char delimiter) {
            return new Format(delimiter, nothing);
        }

        Format withNothing(String nothing) {
            return new Format(delimiter, nothing);
        }

        void write(StringBuilder out, List<String> values) {
            synchronized (writeLock) {
                boolean first = true;
                for (String value : values) {
                    if (!first) {
                        out.append(delimiter);
                    }
                    first = false;
                    if (value != null) {
                        out.append(value);
                    } else if (nothing != null) {
                        out.append(nothing);
                    }
                }
                out.append('\n');
            }
        }
    }

    public static void main(String[] args) {
        List<String> values = new ArrayList<>();
        values.add("one");
        values.add(null);
        values.add("three");
        StringBuilder out = new StringBuilder();
        for (Format format : List.of(Format.PLAIN, Format.TABS, Format.PLAIN.withNothing("-"), Format.TABS.withNothing("null"))) {
            format.write(out, values);
        }
        System.out.print(out);
    }
}

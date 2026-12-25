import java.util.*;

/** Settings that go from a builder to a style and back, most of which nothing sets. */
public class Preferences {
    enum Case { KEEP, UPPER, LOWER }

    static final class Style {
        static final Style PLAIN = new Style(new Builder());
        static final Style LOUD = PLAIN.toBuilder().mode(Case.UPPER).get();

        private final Case mode;
        private final boolean quoted;
        private final boolean trimmed;
        private final String prefix;
        private final String[] columns;
        private final char mark;

        private Style(Builder b) {
            this.mode = b.mode;
            this.quoted = b.quoted;
            this.trimmed = b.trimmed;
            this.prefix = b.prefix;
            this.columns = b.columns;
            this.mark = b.mark;
        }

        Builder toBuilder() {
            return new Builder(this);
        }

        String show(String word) {
            String text = trimmed ? word.trim() : word;
            if (mode == Case.UPPER) {
                text = text.toUpperCase();
            } else if (mode == Case.LOWER) {
                text = text.toLowerCase();
            }
            if (columns != null && columns.length > 1) {
                text = columns[0] + text;
            }
            if (prefix != null) {
                text = prefix + text;
            }
            return quoted ? mark + text + mark : text;
        }
    }

    static final class Builder {
        private Case mode = Case.KEEP;
        private boolean quoted;
        private boolean trimmed = true;
        private String prefix;
        private String[] columns;
        private char mark = '\'';

        Builder() {
        }

        Builder(Style from) {
            this.mode = from.mode;
            this.quoted = from.quoted;
            this.trimmed = from.trimmed;
            this.prefix = from.prefix;
            this.columns = from.columns;
            this.mark = from.mark;
        }

        Builder mode(Case mode) {
            this.mode = mode;
            return this;
        }

        Builder quoted(boolean quoted) {
            this.quoted = quoted;
            return this;
        }

        Style get() {
            return new Style(this);
        }
    }

    static int count(List<String> words, boolean twice) {
        if (words.isEmpty()) {
            return 0;
        }
        int one = twice ? 2 : 1;
        return one + count(words.subList(1, words.size()), twice);
    }

    public static void main(String[] args) {
        List<String> words = List.of(" one", "Two ", " Three ");
        for (String w : words) {
            System.out.println(Style.PLAIN.show(w) + " " + Style.LOUD.show(w) + " " + Style.LOUD.toBuilder().quoted(true).get().show(w));
        }
        System.out.println(count(words, false));
    }
}

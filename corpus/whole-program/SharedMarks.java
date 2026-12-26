import java.util.ArrayList;
import java.util.BitSet;
import java.util.List;

/** Letters that have to be marked in a text: sets that are made of others, and one that two have. */
public class SharedMarks {
    static class Letters {
        private final BitSet set;

        private Letters(Builder builder) {
            this.set = builder.set;
        }

        boolean has(char c) {
            return set.get(c);
        }

        Builder more() {
            return new Builder((BitSet) set.clone());
        }

        static Builder builder() {
            return new Builder(new BitSet());
        }
    }

    static class Builder {
        private final BitSet set;

        private Builder(BitSet set) {
            this.set = set;
        }

        Builder with(char c) {
            set.set(c);
            return this;
        }

        Builder withAll(String letters) {
            for (int i = 0; i < letters.length(); i++) {
                with(letters.charAt(i));
            }
            return this;
        }

        Letters build() {
            return new Letters(this);
        }
    }

    static class Escaper {
        private final Letters inText = Letters.builder().withAll("[]<>`*_&\\").build();
        private final Letters inHeadings = inText.more().withAll("#").build();

        String escape(String text, boolean heading) {
            Letters marked = heading ? inHeadings : inText;
            StringBuilder out = new StringBuilder();
            for (char c : text.toCharArray()) {
                if (marked.has(c)) {
                    out.append('\\');
                }
                out.append(c);
            }
            return out.toString();
        }
    }

    static void tag(StringBuilder out, String name, List<String[]> attributes) {
        out.append('<').append(name);
        if (!attributes.isEmpty()) {
            for (String[] attribute : attributes) {
                out.append(' ').append(attribute[0]);
                if (attribute[1] != null) {
                    out.append("=\"").append(attribute[1]).append('"');
                }
            }
        }
        out.append('>');
    }

    public static void main(String[] args) {
        Escaper escaper = new Escaper();
        for (String text : new String[] {"# a *b* & c", "x_y <z>", "plain", "[1] #2"}) {
            System.out.println(escaper.escape(text, false) + " | " + escaper.escape(text, true));
        }
        List<String[]> attributes = new ArrayList<>();
        StringBuilder out = new StringBuilder();
        tag(out, "hr", attributes);
        attributes.add(new String[] {"href", "a.html"});
        attributes.add(new String[] {"hidden", null});
        tag(out, "a", attributes);
        System.out.println(out);
        for (String word : "\\n x 'y' '".split(" ")) {
            String kind = word.charAt(0) == '\\' ? "escape" : word.charAt(0) != '\'' ? "word" : "quote";
            System.out.println(word + " " + kind);
        }
    }
}

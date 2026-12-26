import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Objects that stand in for a builder or a matcher that the program made for them. */
public class StandIns {
    /** What texts are written to. */
    static abstract class Out {
        abstract Out write(CharSequence text);

        abstract Out write(char c);

        abstract Out write(char[] letters, int from, int length);

        static Out to(StringBuilder text) {
            return new TextOut(text);
        }
    }

    static final class TextOut extends Out {
        private final StringBuilder text;

        private TextOut(StringBuilder text) {
            this.text = text;
        }

        @Override
        TextOut write(CharSequence more) {
            text.append(more);
            return this;
        }

        @Override
        TextOut write(char c) {
            text.append(c);
            return this;
        }

        @Override
        Out write(char[] letters, int from, int length) {
            text.append(letters, from, length);
            return this;
        }

        @Override
        public String toString() {
            return text.toString();
        }
    }

    /** A pattern that a program can have made by one library or another. */
    static class Rule {
        private final Pattern pattern;

        Rule(String pattern) {
            this.pattern = Pattern.compile(pattern);
        }

        Finder finder(CharSequence text) {
            return new PatternFinder(pattern.matcher(text));
        }

        interface Finder {
            boolean find();
        }

        private static final class PatternFinder implements Finder {
            private final Matcher matcher;

            PatternFinder(Matcher matcher) {
                this.matcher = matcher;
            }

            @Override
            public boolean find() {
                return matcher.find();
            }
        }
    }

    record Tag(String name, String... inside) {
        void write(Out out, int depth) {
            for (int i = 0; i < depth; i++) {
                out.write("  ");
            }
            out.write('<').write(name).write('>');
            char[] letters = String.join(" ", inside).toCharArray();
            out.write(letters, 0, letters.length);
            out.write("</").write(name).write(">\n");
        }
    }

    private static final Pattern STEP = Pattern.compile("(([+-])?(\\d+)?)n(\\s*([+-])?\\s*\\d+)?");
    private static final Pattern OFFSET = Pattern.compile("([+-])?(\\d+)");

    static int[] parse(String text) {
        final int step;
        final int offset;
        if ("odd".equals(text)) {
            step = 2;
            offset = 1;
        } else {
            Matcher steps;
            Matcher offsets;
            if ((steps = STEP.matcher(text)).matches()) {
                if (steps.group(3) != null) {
                    step = Integer.parseInt(steps.group(1).replaceFirst("^\\+", ""));
                } else {
                    step = "-".equals(steps.group(2)) ? -1 : 1;
                }
                offset = steps.group(4) != null ? Integer.parseInt(steps.group(4).replaceFirst("^\\+", "")) : 0;
            } else if ((offsets = OFFSET.matcher(text)).matches()) {
                step = 0;
                offset = Integer.parseInt(offsets.group().replaceFirst("^\\+", ""));
            } else {
                throw new IllegalArgumentException("Could not read '" + text + "'");
            }
        }
        return new int[] {step, offset};
    }

    public static void main(String[] args) {
        StringBuilder all = new StringBuilder();
        Tag[] tags = {new Tag("b", "one", "two"), new Tag("i"), new Tag("em", "x")};
        for (int i = 0; i < tags.length; i++) {
            tags[i].write(Out.to(all), i);
        }
        System.out.print(all);
        System.out.println(all.length());
        Rule[] rules = {new Rule("t[a-z]+"), new Rule("^\\s*<i>")};
        for (Tag tag : tags) {
            StringBuilder one = new StringBuilder("+");
            tag.write(Out.to(one), 1);
            int found = 0;
            for (Rule rule : rules) {
                if (rule.finder(one.substring(1)).find()) {
                    found++;
                }
            }
            System.out.print(found + one.toString());
        }
        for (String text : new String[] {"odd", "3n+2", "-n+4", "n", "+7", "-2n", "x"}) {
            try {
                int[] read = parse(text);
                System.out.println(text + ": " + read[0] + "n + " + read[1]);
            } catch (IllegalArgumentException e) {
                System.out.println(e.getMessage());
            }
        }
    }
}

import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.regex.Pattern;

public class TestsShown {
    static final class Rule {
        private final Pattern pattern;

        Rule(Pattern pattern) {
            this.pattern = pattern;
        }

        boolean finds(String text) {
            return pattern.matcher(text).find();
        }

        @Override
        public String toString() {
            return pattern.toString();
        }
    }

    abstract static class Test {
        abstract boolean holds(String text);
    }

    static final class Finds extends Test {
        private final Rule rule;
        private final String name;

        Finds(String name, Rule rule) {
            this.name = name;
            this.rule = rule;
        }

        boolean holds(String text) {
            return rule != null && rule.finds(text);
        }

        int length() {
            String shown = rule == null ? "" : rule.toString();
            return shown.length() + (shown.startsWith("^") ? 100 : 0);
        }

        @Override
        public String toString() {
            return String.format("%s~%s", name, rule) + "/" + rule;
        }
    }

    static final class Within extends Test {
        private final Test inner;

        Within(Test inner) {
            this.inner = inner;
        }

        boolean holds(String text) {
            return inner.holds(text.substring(1));
        }

        @Override
        public String toString() {
            return "(" + inner + ")";
        }
    }

    static class Names extends ArrayList<String> {
        Names(List<String> all) {
            super(all);
        }

        Names and(Names more) {
            if (more.isEmpty()) return this;
            Iterator<String> one = this.iterator();
            Iterator<String> other = more.iterator();
            Names out = new Names(new ArrayList<>());
            String first = one.hasNext() ? one.next() : null;
            String second = other.hasNext() ? other.next() : null;
            while (first != null || second != null) {
                if (second == null || first != null && first.compareTo(second) <= 0) {
                    out.add(first);
                    first = one.hasNext() ? one.next() : null;
                } else {
                    out.add(second);
                    second = other.hasNext() ? other.next() : null;
                }
            }
            return out;
        }
    }

    public static void main(String[] args) {
        List<Test> tests = new ArrayList<>();
        tests.add(new Finds("a", new Rule(Pattern.compile("a+"))));
        Finds second = new Finds("b", new Rule(Pattern.compile("^b")));
        System.out.println(second.length() + " " + new Finds("", null).length());
        tests.add(new Within(second));
        tests.add(new Finds("none", args.length > 3 ? new Rule(Pattern.compile(args[0])) : null));
        for (Test test : tests) {
            System.out.println(test + " " + test.holds("ab") + " " + test.holds("cd"));
        }
        Names some = new Names(List.of("ada", "bob", "eve"));
        Names more = new Names(List.of("bea", "dan"));
        System.out.println(some.and(more) + " " + some.and(more).size() + " " + some.and(new Names(List.of())));
    }
}

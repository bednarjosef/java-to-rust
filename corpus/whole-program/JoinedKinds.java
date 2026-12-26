import java.util.ArrayList;
import java.util.Collection;
import java.util.Iterator;
import java.util.List;

/** Lists of things of several classes that one method joins to a text. */
public class JoinedKinds {
    static class Joiner {
        final StringBuilder out = new StringBuilder();
        final String between;
        boolean first = true;

        Joiner(String between) {
            this.between = between;
        }

        Joiner add(Object part) {
            if (!first) {
                out.append(between);
            }
            out.append(part);
            first = false;
            return this;
        }

        String complete() {
            return out.toString();
        }
    }

    static String join(Collection<?> parts, String between) {
        return join(parts.iterator(), between);
    }

    static String join(Iterator<?> parts, String between) {
        if (!parts.hasNext()) {
            return "";
        }
        String start = parts.next().toString();
        if (!parts.hasNext()) {
            return start;
        }
        Joiner joiner = new Joiner(between);
        joiner.add(start);
        while (parts.hasNext()) {
            joiner.add(parts.next());
        }
        return joiner.complete();
    }

    static abstract class Test {
        int asked;

        abstract boolean holds(int n);

        boolean ask(int n) {
            asked++;
            return holds(n);
        }
    }

    static class Over extends Test {
        final int least;

        Over(int least) {
            this.least = least;
        }

        @Override
        boolean holds(int n) {
            return n > least;
        }

        @Override
        public String toString() {
            return ">" + least;
        }
    }

    static class All extends Test {
        final List<Test> tests = new ArrayList<>();

        All(List<Test> tests) {
            this.tests.addAll(tests);
        }

        @Override
        boolean holds(int n) {
            for (Test test : tests) {
                if (!test.ask(n)) {
                    return false;
                }
            }
            return true;
        }

        @Override
        public String toString() {
            return "(" + join(tests, " and ") + ")";
        }
    }

    static class Way {
        final List<Test> steps;
        final char lead;

        Way(List<Test> steps, char lead) {
            this.steps = steps;
            this.lead = lead;
        }

        Test test() {
            return steps.size() == 1 ? steps.get(0) : new All(steps);
        }

        @Override
        public String toString() {
            return lead + join(steps, "" + lead);
        }
    }

    public static void main(String[] args) {
        Test low = new Over(2);
        Test high = new Over(10);
        List<Way> ways = new ArrayList<>();
        ways.add(new Way(List.of(low), '+'));
        ways.add(new Way(List.of(low, high), '~'));
        Test all = new All(List.of(low, ways.get(1).test()));
        System.out.println(all.ask(5) + " " + all.ask(12) + " " + low.asked + " " + high.asked);
        System.out.println(all + " " + join(ways, ", ") + " " + join(List.of("a", "b"), "/"));
        for (Way way : ways) {
            System.out.println(way.lead + " " + way.steps.size() + " " + way.test());
        }
        Joiner joiner = new Joiner(" ");
        System.out.println(joiner.add(low).add(3).add("text").add(ways.get(0)).complete());
    }
}

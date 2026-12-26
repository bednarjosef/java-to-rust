import java.util.ArrayList;
import java.util.List;

/** Constructors that call a longer one of their class, with what they get, with constants, or with more. */
public class WaysToBegin {
    static class Plan {
        final String name;
        final List<String> steps = new ArrayList<>();
        final int from;
        final int to;
        String note = "";

        Plan(String text, int most, boolean strict) {
            int colon = text.indexOf(':');
            if (strict && colon < 0) {
                throw new IllegalArgumentException("no name in " + text);
            }
            name = colon < 0 ? "?" : text.substring(0, colon);
            String rest = text.substring(colon + 1);
            for (String step : rest.split(",")) {
                if (steps.size() == most) {
                    break;
                }
                if (!step.isBlank()) {
                    steps.add(step.strip());
                }
            }
            from = steps.isEmpty() ? -1 : steps.get(0).length();
            to = steps.isEmpty() ? -1 : steps.get(steps.size() - 1).length();
        }

        Plan(String text) {
            this(text, 3, true);
        }

        Plan() {
            this("empty:");
        }

        Plan(int count, String step) {
            this("repeated:" + (step + ",").repeat(count), count, false);
            note = count + " times";
            steps.add("end");
        }

        String shown() {
            return name + steps + from + "-" + to + note;
        }
    }

    record Pair<A, B>(A first, B second, int size) {
        Pair {
            if (size < 0) {
                throw new IllegalArgumentException("size " + size);
            }
            if (first == null) {
                throw new IllegalArgumentException("no first");
            }
            if (second == null) {
                throw new IllegalArgumentException("no second");
            }
            size = size == 0 ? 1 : size;
            size = size > 100 ? 100 : size;
        }

        Pair(A first, B second) {
            this(first, second, first.toString().length() + second.toString().length());
        }
    }

    public static void main(String[] args) {
        System.out.println(new Plan("walk: left, right, on, back").shown());
        System.out.println(new Plan().shown() + " " + new Plan(2, "hop").shown() + " " + new Plan("a,b", 9, false).shown());
        try {
            System.out.println(new Plan("nothing").shown());
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(new Pair<>("ab", 123) + " " + new Pair<>(1.5, 'c', 500).size());
    }
}

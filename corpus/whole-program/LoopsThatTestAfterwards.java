import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** The first time around, a `do` loop has not asked yet what its condition asks. */
public class LoopsThatTestAfterwards {
    sealed interface Part permits Word, Group {}

    record Word(String text) implements Part {}

    record Group(Part inner) implements Part {}

    static int pull(Deque<Integer> queue) {
        int sum = 0;
        do {
            Integer next = queue.poll();
            if (next == null) {
                return -1;
            }
            sum += next;
        } while (sum < 5 && !queue.isEmpty());
        return sum;
    }

    static int last(List<Integer> list) {
        int steps = 0;
        do {
            if (list.isEmpty()) {
                return -steps;
            }
            steps += list.remove(list.size() - 1);
        } while (!list.isEmpty());
        return steps;
    }

    static String depth(Part part) {
        int depth = 0;
        do {
            if (part instanceof Group group) {
                part = group.inner();
            } else {
                return "a word at " + depth;
            }
            depth++;
        } while (part instanceof Group);
        return depth + " " + part;
    }

    static int follow(Map<String, String> next, String at) {
        int steps = 0;
        do {
            if (!next.containsKey(at)) {
                return -1;
            }
            at = next.get(at);
            steps++;
        } while (next.containsKey(at));
        return steps;
    }

    static int divide(int[] by, int n) {
        int i = 0;
        do {
            if (by[i] != 0) {
                n /= by[i];
            }
            i++;
        } while (i < by.length && by[i] != 0);
        return n;
    }

    static String numbers(String text) {
        Matcher m = Pattern.compile("[0-9]+").matcher(text);
        StringBuilder out = new StringBuilder();
        if (!m.find()) {
            return "none";
        }
        do {
            out.append(m.group()).append(';');
        } while (m.find());
        return out.toString();
    }

    static String until(String text) {
        String found = null;
        int from = 0;
        do {
            if (found != null) {
                from += found.length();
            }
            found = from < text.length() ? text.substring(from, Math.min(from + 2, text.length())) : null;
        } while (found != null);
        return "stops at " + from;
    }

    public static void main(String[] args) {
        System.out.println(pull(new ArrayDeque<>(List.of(1, 2, 7, 3))) + " " + pull(new ArrayDeque<>()));
        System.out.println(last(new ArrayList<>(List.of(1, 2, 3))) + " " + last(new ArrayList<>()));
        System.out.println(depth(new Word("a")) + ", " + depth(new Group(new Group(new Word("b")))));
        Map<String, String> next = new HashMap<>(Map.of("a", "b", "b", "c"));
        System.out.println(follow(next, "a") + " " + follow(next, "c"));
        System.out.println(divide(new int[] {0, 2, 5}, 100) + " " + divide(new int[] {4, 5, 0, 7}, 100));
        System.out.println(numbers("a12 b3") + " " + numbers("none"));
        System.out.println(until("abcde") + ", " + until(""));
    }
}

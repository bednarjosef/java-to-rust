import java.util.*;

/** A stack that is a deque, and an object with a list that nothing reads. */
public class PatternMatcher {
    static final int MATCH = 256, SPLIT = 257;

    static class State {
        int symbol;
        State out, other;
        int lastList;

        State(int symbol, State out, State other) {
            this.symbol = symbol;
            this.out = out;
            this.other = other;
        }
    }

    static class Fragment {
        final State start;
        final List<State[]> unused = new ArrayList<>();
        State end;
        Fragment(State start, State end) { this.start = start; this.end = end; }
    }

    private final State start;
    private int listId;
    private int states;

    PatternMatcher(String pattern) {
        Deque<Fragment> stack = new ArrayDeque<>();
        State match = new State(MATCH, null, null);
        for (char c : postfix(pattern).toCharArray()) {
            switch (c) {
                case '.': {
                    Fragment second = stack.pop();
                    Fragment first = stack.pop();
                    first.end.out = second.start;
                    stack.push(new Fragment(first.start, second.end));
                    break;
                }
                case '|': {
                    Fragment second = stack.pop();
                    Fragment first = stack.pop();
                    State join = node(SPLIT, null, null);
                    first.end.out = join;
                    second.end.out = join;
                    stack.push(new Fragment(node(SPLIT, first.start, second.start), join));
                    break;
                }
                case '*': {
                    Fragment f = stack.pop();
                    State split = node(SPLIT, null, f.start);
                    f.end.out = split;
                    stack.push(new Fragment(split, split));
                    break;
                }
                default: {
                    State s = node(c, null, null);
                    stack.push(new Fragment(s, s));
                }
            }
        }
        Fragment whole = stack.pop();
        whole.end.out = match;
        start = whole.start;
    }

    private State node(int symbol, State out, State other) {
        states++;
        return new State(symbol, out, other);
    }

    static String postfix(String pattern) {
        StringBuilder out = new StringBuilder();
        Deque<int[]> groups = new ArrayDeque<>();
        int atoms = 0, bars = 0;
        for (char c : pattern.toCharArray()) {
            switch (c) {
                case '(' -> {
                    if (atoms > 1) { atoms--; out.append('.'); }
                    groups.push(new int[] {atoms, bars});
                    atoms = 0;
                    bars = 0;
                }
                case '|' -> {
                    while (--atoms > 0) out.append('.');
                    bars++;
                }
                case ')' -> {
                    while (--atoms > 0) out.append('.');
                    for (; bars > 0; bars--) out.append('|');
                    int[] group = groups.pop();
                    atoms = group[0] + 1;
                    bars = group[1];
                }
                case '*' -> out.append(c);
                default -> {
                    if (atoms > 1) { atoms--; out.append('.'); }
                    out.append(c);
                    atoms++;
                }
            }
        }
        while (--atoms > 0) out.append('.');
        for (; bars > 0; bars--) out.append('|');
        return out.toString();
    }

    private void add(List<State> list, State s) {
        if (s == null || s.lastList == listId) return;
        s.lastList = listId;
        if (s.symbol == SPLIT) {
            add(list, s.out);
            add(list, s.other);
        } else {
            list.add(s);
        }
    }

    boolean matches(String text) {
        List<State> current = new ArrayList<>(), next = new ArrayList<>();
        listId++;
        add(current, start);
        for (int i = 0; i < text.length(); i++) {
            listId++;
            next.clear();
            for (State s : current) {
                if (s.symbol == text.charAt(i)) add(next, s.out);
            }
            List<State> swap = current;
            current = next;
            next = swap;
        }
        for (State s : current) {
            if (s.symbol == MATCH) return true;
        }
        return false;
    }

    public static void main(String[] args) {
        String[][] cases = {
            {"a(b|c)*d", "abcbcd", "ad", "abca", "abcbd"},
            {"(ab)*c", "c", "ababc", "abab"},
            {"x|yz*", "x", "y", "yzzz", "xz"},
        };
        for (String[] c : cases) {
            PatternMatcher m = new PatternMatcher(c[0]);
            System.out.println(c[0] + " -> " + postfix(c[0]) + " (" + m.states + " states)");
            for (int i = 1; i < c.length; i++) {
                System.out.println("  " + c[i] + ": " + m.matches(c[i]));
            }
        }
        PatternMatcher slow = new PatternMatcher("(a|aa)*b");
        StringBuilder many = new StringBuilder();
        for (int i = 0; i < 2000; i++) many.append('a');
        System.out.println(slow.matches(many.toString()));
        System.out.println(slow.matches(many + "b"));
    }
}

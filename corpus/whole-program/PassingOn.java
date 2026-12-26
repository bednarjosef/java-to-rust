import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;

/** Calls that pass on what they are given, in another order or after a change, and constants in a match. */
public class PassingOn {
    static final int A = 1;
    static final int ALSO_A = 1;
    static final int B = 2;
    static int calls = 0;
    int size = 3;

    static int less(int a, int b) {
        return a - b;
    }

    static int turned(int a, int b) {
        return less(b, a);
    }

    static int twice(int a) {
        return less(a, a);
    }

    static int next() {
        return ++calls;
    }

    int grown(int by) {
        size += by;
        return size;
    }

    int both(int first, int second) {
        return less(first, second) * size;
    }

    int sized(int by) {
        return both(size, by);
    }

    static String name(int kind) {
        int B = kind + 1;
        switch (kind) {
            case A:
                return "A" + ALSO_A;
            case PassingOn.B:
                return "B" + B;
            default:
                return "?" + B;
        }
    }

    static String top(Deque<Integer> stack, List<String> log) {
        if (!stack.isEmpty() && stack.peek() == 5) {
            stack.pop();
            log.add("five");
        } else if (!stack.isEmpty() && stack.peek() > 5) {
            stack.push(stack.peek() - 5);
            log.add("more");
        } else {
            log.add("none");
        }
        return log + " " + stack;
    }

    static List<String> added(List<String> to, String what) {
        List<String> kept = to;
        to.add(what);
        if (kept.size() > 2) {
            to = new ArrayList<>(kept);
            to.add("more");
        }
        return to;
    }

    public static void main(String[] args) {
        System.out.println(turned(next(), next()) + " " + twice(next()) + " " + calls);
        PassingOn p = new PassingOn();
        System.out.println(p.both(p.grown(1), p.grown(2)) + " " + p.sized(p.grown(3)) + " " + p.size);
        System.out.println(name(1) + name(2) + name(3));
        Deque<Integer> stack = new ArrayDeque<>(List.of(8));
        List<String> log = new ArrayList<>();
        for (int i = 0; i < 4; i++) {
            System.out.println(top(stack, log));
            if (i == 1) {
                stack.push(5);
            }
        }
        List<String> all = new ArrayList<>(List.of("x"));
        List<String> one = added(all, "y");
        List<String> two = added(all, "z");
        one.add("!");
        System.out.println(all + " " + one + " " + two);
    }
}

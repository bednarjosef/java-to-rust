import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;
import java.util.PriorityQueue;
import java.util.Stack;

public class EndsNamed {
    record Job(String name, int due) {
    }

    private final List<Integer> stack = new ArrayList<>();
    private final Deque<Job> jobs = new ArrayDeque<>();

    static int[] smallerBefore(int[] values) {
        Stack<Integer> open = new Stack<>();
        int[] before = new int[values.length];
        for (int i = 0; i < values.length; i++) {
            while (!open.isEmpty() && values[open.peek()] >= values[i]) {
                open.pop();
            }
            before[i] = open.isEmpty() ? -1 : open.peek();
            open.push(i);
        }
        while (!open.isEmpty()) {
            open.pop();
        }
        return before;
    }

    static int rank(char c) {
        return switch (c) {
            case '+', '-' -> 1;
            case '*', '/' -> 2;
            default -> 0;
        };
    }

    static String postfix(String text) {
        StringBuilder out = new StringBuilder();
        Deque<Character> signs = new ArrayDeque<>();
        for (char c : text.toCharArray()) {
            if (Character.isLetterOrDigit(c)) {
                out.append(c);
            } else if (c == '(') {
                signs.push(c);
            } else if (c == ')') {
                while (!signs.isEmpty() && signs.peek() != '(') {
                    out.append(signs.pop());
                }
                signs.pop();
            } else {
                while (!signs.isEmpty() && rank(signs.peek()) >= rank(c)) {
                    out.append(signs.pop());
                }
                signs.push(c);
            }
        }
        while (!signs.isEmpty()) {
            out.append(signs.pop());
        }
        return out.toString();
    }

    void push(int x) {
        if (stack.isEmpty() || x <= stack.get(stack.size() - 1)) {
            stack.add(x);
        }
    }

    Integer least() {
        return stack.isEmpty() ? null : stack.get(stack.size() - 1);
    }

    int leastOr(int other) {
        if (stack.isEmpty()) {
            return other;
        }
        return stack.get(stack.size() - 1);
    }

    int take() {
        if (stack.isEmpty()) {
            throw new IllegalStateException("nothing left");
        }
        return stack.remove(stack.size() - 1);
    }

    String due(int now) {
        StringBuilder out = new StringBuilder();
        while (!jobs.isEmpty() && jobs.peekFirst().due() <= now) {
            Job job = jobs.pollFirst();
            out.append(job.name()).append(' ');
        }
        if (!jobs.isEmpty()) {
            out.append("then ").append(jobs.peekFirst().name()).append(" at ").append(jobs.peekFirst().due());
        }
        return out.toString();
    }

    static int merge(int[] costs) {
        PriorityQueue<Integer> heap = new PriorityQueue<>();
        for (int c : costs) {
            heap.add(c);
        }
        int sum = 0;
        while (heap.size() > 1) {
            int one = heap.poll() + heap.poll();
            sum += one;
            heap.add(one);
            if (!heap.isEmpty() && heap.peek() > 100) {
                break;
            }
        }
        return sum;
    }

    static int filled(Integer[] slots, int at) {
        if (slots[at] != null) {
            int twice = slots[at] * 2;
            slots[at] = null;
            return twice;
        }
        slots[at] = at;
        return slots[at];
    }

    public static void main(String[] args) {
        StringBuilder shown = new StringBuilder();
        for (int b : smallerBefore(new int[] {3, 1, 4, 1, 5, 9, 2, 6})) {
            shown.append(b).append(' ');
        }
        System.out.println(shown);
        System.out.println(postfix("a+b*(c-d)/e"));
        EndsNamed ends = new EndsNamed();
        System.out.println(ends.least() + " " + ends.leastOr(7));
        for (int x : new int[] {5, 8, 3, 3, 4, 1}) {
            ends.push(x);
        }
        System.out.println(ends.least() + " " + ends.leastOr(7) + " " + ends.take() + " " + ends.take());
        ends.jobs.add(new Job("wash", 2));
        ends.jobs.add(new Job("dry", 4));
        ends.jobs.add(new Job("fold", 9));
        System.out.println(ends.due(4));
        System.out.println(ends.due(10));
        System.out.println(merge(new int[] {4, 3, 2, 6}));
        Integer[] slots = {null, 4, null};
        System.out.println(filled(slots, 1) + filled(slots, 1) + filled(slots, 2) + " " + slots[1]);
        try {
            while (true) {
                ends.take();
            }
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
    }
}

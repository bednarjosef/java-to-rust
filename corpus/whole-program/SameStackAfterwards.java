import java.util.ArrayList;
import java.util.List;
import java.util.Stack;

/** Which list or stack it is, asked after it has changed. */
public class SameStackAfterwards {
    private Stack<Integer> stack = new Stack<>();
    private final List<String> said = new ArrayList<>();

    private static void sort(Stack<Integer> stack) {
        if (stack.isEmpty()) {
            return;
        }
        int top = stack.pop();
        sort(stack);
        insert(stack, top);
    }

    private static void insert(Stack<Integer> stack, int value) {
        if (stack.isEmpty() || value >= stack.peek()) {
            stack.push(value);
            return;
        }
        int top = stack.pop();
        insert(stack, value);
        stack.push(top);
    }

    private void check(boolean good, String what) {
        said.add(what + (good ? " holds" : " does not hold"));
    }

    void sorted() {
        Stack<Integer> before = stack;
        stack.push(3);
        stack.push(1);
        stack.push(2);
        sort(stack);
        check(stack == before, "the same stack");
        check(stack.pop() == 3, "three on top");
    }

    void renewed() {
        Stack<Integer> before = stack;
        stack = new Stack<>();
        stack.push(8);
        check(stack == before, "the same stack");
        check(before.size() == 2, "two left");
    }

    public static void main(String[] args) {
        SameStackAfterwards all = new SameStackAfterwards();
        all.sorted();
        all.renewed();
        all.said.forEach(System.out::println);
        System.out.println(all.stack);
    }
}

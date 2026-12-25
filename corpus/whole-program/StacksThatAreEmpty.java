import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.EmptyStackException;
import java.util.List;
import java.util.NoSuchElementException;
import java.util.Stack;

/** java.util.Stack is a list with a failure of its own, beside lists and queues that have another. */
public class StacksThatAreEmpty {
    static int calculate(String tokens) {
        Stack<Integer> stack = new Stack<>();
        for (String token : tokens.split(" ")) {
            switch (token) {
                case "+" -> stack.push(stack.pop() + stack.pop());
                case "*" -> stack.push(stack.pop() * stack.pop());
                default -> stack.push(Integer.parseInt(token));
            }
        }
        return stack.pop();
    }

    static String tried(String tokens) {
        try {
            return tokens + " = " + calculate(tokens);
        } catch (EmptyStackException e) {
            return tokens + " lacks a number";
        }
    }

    static String lastOf(List<String> names, Deque<String> queue) {
        try {
            return names.isEmpty() ? queue.removeLast() : names.removeLast();
        } catch (NoSuchElementException e) {
            return "nobody";
        }
    }

    public static void main(String[] args) {
        System.out.println(tried("3 4 + 5 *"));
        System.out.println(tried("3 +"));
        Stack<Character> open = new Stack<>();
        for (char c : "f(a[1], {b})".toCharArray()) {
            if ("([{".indexOf(c) >= 0) {
                open.push(c);
            } else if (")]}".indexOf(c) >= 0) {
                System.out.println(open.peek() + ".." + c + " at depth " + open.size());
                open.pop();
            }
        }
        System.out.println(open.empty() + " " + open);
        Stack<String> path = new Stack<>();
        path.push("root");
        path.push("etc");
        path.add("hosts");
        System.out.println(path + " " + path.get(0) + " " + path.size());
        for (String part : path) {
            System.out.print("/" + part);
        }
        System.out.println();
        List<String> names = new ArrayList<>(List.of("Ada"));
        Deque<String> queue = new ArrayDeque<>(List.of("Bob"));
        System.out.println(lastOf(names, queue) + " " + lastOf(names, queue) + " " + lastOf(names, queue));
    }
}

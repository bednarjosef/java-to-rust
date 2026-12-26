import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Deque;
import java.util.LinkedList;
import java.util.List;
import java.util.NoSuchElementException;
import java.util.Queue;
import java.util.Stack;

/** What is looked at and then taken away, and what is only made to be walked. */
public class TakenAndWalkedOnce {
    static int breadthFirst(List<List<Integer>> next) {
        List<Boolean> seen = new ArrayList<>();
        for (int i = 0; i < next.size(); i++) {
            seen.add(false);
        }
        seen.set(0, true);
        Queue<Integer> queue = new LinkedList<>();
        queue.add(0);
        int met = 0;
        while (!queue.isEmpty()) {
            int at = queue.peek();
            queue.remove();
            met++;
            for (int to : next.get(at)) {
                if (!seen.get(to)) {
                    seen.set(to, true);
                    queue.add(to);
                }
            }
        }
        return met;
    }

    static boolean isBalanced(String text) {
        Stack<Character> open = new Stack<>();
        char[] letters = text.toCharArray();
        for (char c : letters) {
            if (c == '(' || c == '[') {
                open.push(c);
            } else {
                if (open.isEmpty()) {
                    return false;
                }
                char last = open.peek();
                open.pop();
                if (last == '(' && c != ')' || last == '[' && c != ']') {
                    return false;
                }
            }
        }
        return open.isEmpty();
    }

    /** Nothing is there, or something is missing that has to be there. */
    static String front(Deque<String> names) {
        String first = names.peekFirst();
        names.pollFirst();
        try {
            String second = names.peekFirst();
            names.removeFirst();
            return first + ", " + second;
        } catch (NoSuchElementException e) {
            return first + " alone";
        }
    }

    static String spelled(char c) {
        return c + "" + (int) c + " ";
    }

    static String spelled(String text) {
        StringBuilder all = new StringBuilder();
        char[] letters = text.trim().toCharArray();
        for (char c : letters) {
            String one = spelled(c);
            all.append(one);
        }
        return all.toString();
    }

    static String rails(String text, int count) {
        StringBuilder[] rails = new StringBuilder[count];
        for (int i = 0; i < count; i++) {
            rails[i] = new StringBuilder();
        }
        for (int i = 0; i < text.length(); i++) {
            rails[i % count].append(text.charAt(i));
        }
        StringBuilder all = new StringBuilder();
        for (StringBuilder rail : rails) {
            all.append(rail);
        }
        all.reverse();
        return all.toString();
    }

    static String padded(int number, int width) {
        String digits = Integer.toString(number);
        return String.join("", Collections.nCopies(width - digits.length(), "0")) + digits;
    }

    static String which(List<String> names, String a, String b) {
        if (names.indexOf(a) < names.indexOf(b)) {
            return a + " before " + b;
        }
        return names.indexOf(a) == names.indexOf(b) ? "neither" : b + " before " + a;
    }

    /** The loop goes over what was there when it began. */
    static int grow(List<Integer> numbers) {
        List<Integer> then = new ArrayList<>(numbers);
        for (int number : then) {
            numbers.add(number * 10);
        }
        return numbers.size();
    }

    public static void main(String[] args) {
        System.out.println(breadthFirst(List.of(List.of(1, 2), List.of(2, 3), List.of(0), List.of(), List.of(0))));
        System.out.println(isBalanced("([])") + " " + isBalanced("([)]") + " " + isBalanced(")"));
        System.out.println(front(new ArrayDeque<>(List.of("a", "b", "c"))) + "; " + front(new ArrayDeque<>(List.of("a"))));
        System.out.println(front(new ArrayDeque<>()));
        System.out.println(spelled(" ab ") + rails("hello world", 3) + " " + padded(42, 5));
        List<String> names = List.of("Ada", "Bob");
        System.out.println(which(names, "Ada", "Bob") + ", " + which(names, "Ada", "Eve") + ", " + which(names, "Eve", "Dan"));
        List<Integer> numbers = new ArrayList<>(List.of(1, 2));
        System.out.println(grow(numbers) + " " + numbers);
    }
}

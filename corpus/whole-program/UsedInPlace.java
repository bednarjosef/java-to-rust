import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.PriorityQueue;

/** What a list, a map or a queue holds, used where it is. */
public class UsedInPlace {
    static class Levels {
        private final Deque<Integer> open = new ArrayDeque<>();
        private final List<List<Integer>> seen;
        private int most;

        Levels(int count) {
            seen = new ArrayList<>();
            for (int i = 0; i < count; i++) {
                seen.add(new ArrayList<>());
            }
        }

        void enter(int level) {
            if (!open.isEmpty() && level < open.peek()) {
                open.pop();
            }
            open.push(level);
            most = Math.max(most, open.peek() + open.size());
            seen.get(level % seen.size()).add(open.peek() - 1);
        }
    }

    static long ways(int n) {
        Map<Integer, Long> known = new HashMap<>();
        known.put(0, 1L);
        known.put(1, 1L);
        for (int i = 2; i <= n; i++) {
            known.put(i, known.get(i - 1) + known.get(i - 2));
        }
        return known.get(n);
    }

    static double middle(PriorityQueue<Integer> low, PriorityQueue<Integer> high) {
        if (low.size() == high.size()) {
            return ((long) low.peek() + high.peek()) / 2.0;
        }
        return low.peek();
    }

    public static void main(String[] args) {
        Levels levels = new Levels(3);
        for (int level : new int[] {4, 2, 7, 5, 9}) {
            levels.enter(level);
        }
        System.out.println(levels.open + " " + levels.seen + " " + levels.most);
        System.out.println(ways(50));
        PriorityQueue<Integer> low = new PriorityQueue<>((a, b) -> b - a);
        PriorityQueue<Integer> high = new PriorityQueue<>();
        low.add(3);
        low.add(1);
        System.out.println(middle(low, high));
        high.add(6);
        high.add(8);
        System.out.println(middle(low, high) + " " + low.peek());
    }
}

import java.util.Arrays;
import java.util.Comparator;
import java.util.HashMap;
import java.util.Map;
import java.util.PriorityQueue;

/** Queues whose order looks at an array, a map or a field beside them. */
public class QueuesByWay {
    static int[] ways(int[][] graph, int from) {
        int n = graph.length;
        int[] dist = new int[n];
        Arrays.fill(dist, Integer.MAX_VALUE);
        dist[from] = 0;
        PriorityQueue<Integer> open = new PriorityQueue<>((a, b) -> dist[a] != dist[b] ? dist[a] - dist[b] : a - b);
        open.add(from);
        while (!open.isEmpty()) {
            int at = open.poll();
            for (int to = 0; to < n; to++) {
                if (graph[at][to] > 0 && dist[at] + graph[at][to] < dist[to]) {
                    dist[to] = dist[at] + graph[at][to];
                    open.add(to);
                }
            }
        }
        return dist;
    }

    static String words(String text) {
        Map<String, Integer> count = new HashMap<>();
        for (String word : text.split(" ")) {
            count.merge(word, 1, Integer::sum);
        }
        PriorityQueue<String> best = new PriorityQueue<>(
                Comparator.comparing((String word) -> count.get(word)).reversed().thenComparing(word -> word));
        best.addAll(count.keySet());
        StringBuilder out = new StringBuilder();
        while (!best.isEmpty()) {
            String word = best.remove();
            out.append(word).append(count.get(word)).append(' ');
        }
        return out.toString().trim();
    }

    static class Tasks {
        private final int[] urgency;
        private final PriorityQueue<Integer> waiting;

        Tasks(int... urgency) {
            this.urgency = urgency;
            this.waiting = new PriorityQueue<>((a, b) -> Integer.compare(this.urgency[b], this.urgency[a]));
            for (int i = 0; i < urgency.length; i++) {
                waiting.offer(i);
            }
        }

        int next() {
            return waiting.isEmpty() ? -1 : waiting.poll();
        }
    }

    public static void main(String[] args) {
        int[][] graph = {{0, 4, 1, 0}, {4, 0, 2, 5}, {1, 2, 0, 8}, {0, 5, 8, 0}};
        System.out.println(Arrays.toString(ways(graph, 0)));
        System.out.println(words("a b c b a b d d d"));
        Tasks tasks = new Tasks(3, 9, 5, 7);
        for (int task = tasks.next(); task >= 0; task = tasks.next()) {
            System.out.print(task + " ");
        }
        System.out.println();
    }
}

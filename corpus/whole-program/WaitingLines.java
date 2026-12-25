// Queues that give the least element first, in natural, reversed and other orders. Which of two
// equal elements comes first is left open, so none here are equal where it would show.
import java.util.*;

public class WaitingLines {
    record Job(String name, int priority, double cost) {}

    static class Patient implements Comparable<Patient> {
        final String name;
        int urgency;

        Patient(String name, int urgency) {
            this.name = name;
            this.urgency = urgency;
        }

        @Override
        public int compareTo(Patient other) {
            return Integer.compare(other.urgency, urgency);
        }
    }

    static int[] distances(int[][][] roads, int from) {
        int[] best = new int[roads.length];
        Arrays.fill(best, Integer.MAX_VALUE);
        best[from] = 0;
        PriorityQueue<int[]> open = new PriorityQueue<>((a, b) -> a[1] - b[1]);
        open.add(new int[] {from, 0});
        while (!open.isEmpty()) {
            int[] next = open.poll();
            if (next[1] > best[next[0]]) {
                continue;
            }
            for (int[] road : roads[next[0]]) {
                int length = next[1] + road[1];
                if (length < best[road[0]]) {
                    best[road[0]] = length;
                    open.add(new int[] {road[0], length});
                }
            }
        }
        return best;
    }

    static List<String> mostCommon(String text, int n) {
        Map<String, Integer> counts = new TreeMap<>();
        for (String word : text.split(" ")) {
            counts.merge(word, 1, Integer::sum);
        }
        PriorityQueue<Map.Entry<String, Integer>> queue = new PriorityQueue<>(
            (a, b) -> a.getValue().equals(b.getValue())
                ? b.getKey().compareTo(a.getKey())
                : a.getValue() - b.getValue());
        for (Map.Entry<String, Integer> entry : counts.entrySet()) {
            queue.offer(entry);
            if (queue.size() > n) {
                queue.poll();
            }
        }
        List<String> found = new ArrayList<>();
        while (!queue.isEmpty()) {
            found.add(0, queue.poll().getKey());
        }
        return found;
    }

    static double median(int[] numbers) {
        PriorityQueue<Integer> low = new PriorityQueue<>(Collections.reverseOrder());
        PriorityQueue<Integer> high = new PriorityQueue<>();
        for (int n : numbers) {
            low.add(n);
            high.add(low.poll());
            if (high.size() > low.size()) {
                low.add(high.poll());
            }
        }
        return low.size() > high.size() ? low.peek() : (low.peek() + high.peek()) / 2.0;
    }

    public static void main(String[] args) {
        PriorityQueue<Job> jobs =
            new PriorityQueue<>(Comparator.comparingInt(Job::priority).thenComparing(Job::name));
        jobs.add(new Job("paint", 2, 1.5));
        jobs.add(new Job("dig", 1, 7.25));
        jobs.add(new Job("roof", 2, 3.0));
        jobs.add(new Job("sweep", 9, 0.5));
        System.out.println(jobs.size() + " " + jobs.peek().name());
        jobs.removeIf(job -> job.cost() < 1);
        double total = 0;
        for (Job job : jobs) {
            total += job.cost();
        }
        System.out.println(jobs.size() + " " + total);
        while (!jobs.isEmpty()) {
            Job job = jobs.poll();
            System.out.println(job.name() + " " + job.priority());
        }
        System.out.println(jobs.poll() == null);

        PriorityQueue<Patient> patients = new PriorityQueue<>();
        patients.add(new Patient("Ada", 3));
        patients.add(new Patient("Bob", 8));
        patients.add(new Patient("Cyd", 5));
        for (int i = patients.size(); i > 0; i--) {
            System.out.print(patients.remove().name + " ");
        }
        System.out.println();

        PriorityQueue<Double> costs = new PriorityQueue<>(List.of(2.5, 0.25, 9.0));
        costs.addAll(List.of(1.5, 3.5));
        System.out.println(costs.removeIf(cost -> cost > 8) + " " + costs.contains(1.5) + " " + costs.contains(7.0));
        StringBuilder order = new StringBuilder();
        while (costs.size() > 1) {
            order.append(costs.poll()).append(' ');
        }
        System.out.println(order + "left " + costs);

        PriorityQueue<String> words = new PriorityQueue<>((x, y) -> y.length() - x.length());
        Collections.addAll(words, "a", "four", "seven", "to");
        System.out.println(words.poll() + " " + words.poll() + " " + words.size());

        int[][][] roads = {{{1, 7}, {2, 1}}, {{3, 1}}, {{1, 2}, {3, 9}}, {}};
        System.out.println(Arrays.toString(distances(roads, 0)));
        System.out.println(mostCommon("b a c a b a d d d d", 3));
        System.out.println(median(new int[] {5, 3, 8, 1}) + " " + median(new int[] {4, 9, 2}));
    }
}

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Set;
import java.util.stream.Collectors;

/** Lists that start with the same in every place, texts that start with something, and streams that only look. */
public class SameFromTheStart {
    record Job(char id, int deadline, int profit) {}

    static List<List<Integer>> neighbours(int nodes, int[][] edges) {
        List<List<Integer>> out = new ArrayList<>();
        for (int i = 0; i < nodes; i++) {
            out.add(new ArrayList<>());
        }
        for (int[] edge : edges) {
            out.get(edge[0]).add(edge[1]);
            out.get(edge[1]).add(edge[0]);
        }
        return out;
    }

    static String schedule(List<Job> jobs, int size) {
        Boolean[] taken = new Boolean[size];
        Arrays.fill(taken, false);
        String[] names = new String[size];
        Arrays.fill(names, "-");
        for (Job job : jobs) {
            for (int j = job.deadline() - 1; j >= 0; j--) {
                if (j < size && !taken[j]) {
                    taken[j] = true;
                    names[j] = String.valueOf(job.id());
                    break;
                }
            }
        }
        StringBuilder text = new StringBuilder();
        text.append("jobs of ").append(size).append(": ");
        for (int i = 0; i < size; i++) {
            if (i > 0) {
                text.append(", ");
            }
            text.append(names[i]);
        }
        return text.toString();
    }

    static List<List<Integer>> subsets(int[] set) {
        List<List<Integer>> out = new ArrayList<>();
        int n = set.length;
        for (int mask = 0; mask < (1 << n); mask++) {
            List<Integer> one = new ArrayList<>();
            for (int i = 0; i < n; i++) {
                if ((mask & (1 << i)) != 0) {
                    one.add(set[i]);
                }
            }
            out.add(one);
        }
        return out;
    }

    static int upTo(int limit) {
        int sum = 0;
        int[] squares = new int[20];
        for (int i = 0; i <= limit; i++) {
            squares[i] = i * i;
            sum += squares[i];
        }
        return sum;
    }

    static boolean negative(int[] numbers) {
        return Arrays.stream(numbers).anyMatch(n -> n < 0);
    }

    static boolean within(Set<Integer> some, Set<Integer> all) {
        return some.stream().allMatch(all::contains);
    }

    static int latest(List<Job> jobs) {
        return jobs.stream().mapToInt(Job::deadline).max().orElse(0);
    }

    static String profits(List<Job> jobs) {
        return jobs.stream().map(j -> j.id() + "=" + j.profit()).collect(Collectors.joining(" "));
    }

    public static void main(String[] args) {
        System.out.println(neighbours(4, new int[][] {{0, 1}, {1, 2}, {3, 1}}));
        List<Job> jobs = List.of(new Job('a', 2, 100), new Job('c', 2, 27), new Job('d', 1, 25), new Job('e', 3, 15));
        System.out.println(schedule(jobs, 3) + " " + schedule(jobs.subList(3, 4), 4));
        System.out.println(subsets(new int[] {4, 5, 6}));
        System.out.println(upTo(5) + " " + upTo(-1) + " " + upTo(-7));
        System.out.println(negative(new int[] {1, 2}) + " " + negative(new int[] {1, -2}));
        System.out.println(within(Set.of(1, 2), Set.of(1, 2, 3)) + " " + within(Set.of(4), Set.of(1, 2, 3)));
        System.out.println(latest(jobs) + " " + profits(jobs));
    }
}

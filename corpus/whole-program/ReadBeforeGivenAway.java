import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Queue;
import java.util.Set;

/** Objects that are put somewhere, and of which something is read after that. */
public class ReadBeforeGivenAway {
    static class Task {
        final String name;
        final List<String> log = new ArrayList<>();
        int runs;

        Task(String name) {
            this.name = name;
        }

        void run() {
            runs++;
            log.add(name + runs);
        }
    }

    static class Scheduler {
        private final Queue<Task> tasks = new ArrayDeque<>();
        private int longest;

        void add(String name) {
            Task task = new Task(name);
            tasks.add(task);
            if (task.name.length() > longest) {
                longest = task.name.length();
            }
        }

        String next() {
            if (tasks.isEmpty()) {
                return null;
            }
            Task task = tasks.poll();
            task.run();
            tasks.offer(task);
            return task.name;
        }
    }

    static class Turn {
        int count;
    }

    // The count is another one after the object was given away.
    static int late(Queue<Turn> turns) {
        Turn turn = turns.remove();
        turns.add(turn);
        for (Turn each : turns) {
            each.count++;
        }
        return turn.count;
    }

    static Set<Integer> spread(List<Set<Integer>> groups, int from, int to) {
        groups.get(from).addAll(groups.get(to));
        for (int member : groups.get(from)) {
            groups.set(member, groups.get(from));
        }
        return groups.get(to);
    }

    public static void main(String[] args) {
        Scheduler scheduler = new Scheduler();
        System.out.println(scheduler.next());
        scheduler.add("sweep");
        scheduler.add("mark");
        for (int i = 0; i < 3; i++) {
            System.out.print(scheduler.next() + " ");
        }
        System.out.println(scheduler.longest + " " + scheduler.next());
        System.out.println(late(new ArrayDeque<>(List.of(new Turn(), new Turn()))));
        for (Task task : scheduler.tasks) {
            System.out.println(task.log);
        }
        List<Set<Integer>> groups = new ArrayList<>();
        for (int i = 0; i < 3; i++) {
            groups.add(new HashSet<>(Set.of(i)));
        }
        System.out.println(spread(groups, 0, 2) + " " + groups);
    }
}

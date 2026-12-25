import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.PriorityQueue;

/** Queues of objects that other places hold as well, in the order of something that the objects keep. */
public class QueuesOfSharedObjects {
    static class Job implements Comparable<Job> {
        final String name;
        final int priority;
        final long arrival;
        int left;
        Job after;

        Job(String name, int priority, long arrival, int left) {
            this.name = name;
            this.priority = priority;
            this.arrival = arrival;
            this.left = left;
        }

        @Override
        public int compareTo(Job other) {
            if (priority != other.priority) {
                return Integer.compare(other.priority, priority);
            }
            return Long.compare(arrival, other.arrival);
        }
    }

    static class Node {
        int value;
        Node next;

        Node(int value) {
            this.value = value;
        }
    }

    private final PriorityQueue<Job> ready = new PriorityQueue<>();
    private final List<Job> all = new ArrayList<>();

    Job submit(String name, int priority, int left) {
        Job job = new Job(name, priority, all.size(), left);
        ready.add(job);
        all.add(job);
        return job;
    }

    void run() {
        while (!ready.isEmpty()) {
            Job job = ready.poll();
            job.left--;
            System.out.print(job.name + job.left + " ");
            if (job.left > 0) {
                ready.add(job);
            } else if (job.after != null) {
                ready.offer(job.after);
                job.after = null;
            }
        }
        System.out.println();
    }

    static Node list(int... values) {
        Node first = null;
        for (int i = values.length - 1; i >= 0; i--) {
            Node node = new Node(values[i]);
            node.next = first;
            first = node;
        }
        return first;
    }

    static Node merged(List<Node> lists) {
        PriorityQueue<Node> heads = new PriorityQueue<>(Comparator.comparingInt(n -> n.value));
        for (Node head : lists) {
            if (head != null) {
                heads.add(head);
            }
        }
        Node start = new Node(0);
        Node last = start;
        while (!heads.isEmpty()) {
            Node least = heads.poll();
            last.next = least;
            last = least;
            if (least.next != null) {
                heads.add(least.next);
            }
        }
        return start.next;
    }

    public static void main(String[] args) {
        QueuesOfSharedObjects jobs = new QueuesOfSharedObjects();
        jobs.submit("a", 1, 2);
        Job b = jobs.submit("b", 3, 1);
        jobs.submit("c", 3, 3);
        Job late = new Job("late", 2, 9, 1);
        b.after = late;
        late.left = 2;
        System.out.println(jobs.ready.peek().name + " of " + jobs.ready.size());
        jobs.run();
        for (Job job : jobs.all) {
            System.out.print(job.name + ":" + job.left + " ");
        }
        System.out.println(late.left);

        for (Node n = merged(List.of(list(1, 4, 7), list(2, 5), list(3, 6, 8, 9))); n != null; n = n.next) {
            System.out.print(n.value + " ");
        }
        System.out.println();

        PriorityQueue<Job> byName = new PriorityQueue<>((x, y) -> y.name.compareTo(x.name));
        byName.addAll(jobs.all);
        System.out.println(byName.contains(b) + " " + byName.contains(late));
        byName.remove(b);
        while (!byName.isEmpty()) {
            System.out.print(byName.poll().name + " ");
        }
        System.out.println();
    }
}

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.TreeSet;

/** Orders that compare one field after another, in the ways that programs write them. */
public class OrdersOfFields {
    /** In the order of its fields. */
    record Version(int major, int minor, String tag) implements Comparable<Version> {
        @Override
        public int compareTo(Version other) {
            int order = Integer.compare(major, other.major);
            if (order != 0) {
                return order;
            }
            order = Integer.compare(minor, other.minor);
            if (order != 0) {
                return order;
            }
            return tag.compareTo(other.tag);
        }
    }

    /** The highest priority first, and then by name. */
    static final class Task implements Comparable<Task> {
        final String name;
        final int priority;

        Task(String name, int priority) {
            this.name = name;
            this.priority = priority;
        }

        @Override
        public int compareTo(Task other) {
            if (priority != other.priority) {
                return Integer.compare(other.priority, priority);
            }
            return name.compareTo(other.name);
        }
    }

    public static void main(String[] args) {
        TreeSet<Version> versions = new TreeSet<>();
        for (int i = 0; i < 12; i++) {
            versions.add(new Version(i % 3, i * 7 % 4, i % 2 == 0 ? "beta" : "alpha"));
        }
        for (Version v : versions) {
            System.out.println(v.major() + "." + v.minor() + "-" + v.tag());
        }

        List<Task> tasks = new ArrayList<>();
        String[] names = {"write", "read", "plan", "test", "ship"};
        for (int i = 0; i < names.length; i++) {
            tasks.add(new Task(names[i], i * 3 % 4));
        }
        Collections.sort(tasks);
        for (Task t : tasks) {
            System.out.println(t.priority + " " + t.name);
        }

        tasks.sort((a, b) -> {
            int order = Integer.compare(a.name.length(), b.name.length());
            if (order == 0) {
                order = b.name.compareTo(a.name);
            }
            return order;
        });
        for (Task t : tasks) {
            System.out.println(t.name);
        }
    }
}

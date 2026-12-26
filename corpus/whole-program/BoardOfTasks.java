import java.util.*;

/** A board that all the tasks belong to, a counter that starts at 1, and an exception that keeps a list. */
public class BoardOfTasks {
    static class CycleException extends Exception {
        private final List<String> path;

        CycleException(List<String> path) {
            super("cycle: " + String.join(" -> ", path));
            this.path = path;
        }

        List<String> getPath() { return path; }
    }

    static class Task {
        private static int nextId = 1;
        final int id;
        final String name;
        final List<Task> needs = new ArrayList<>();
        boolean done;

        Task(String name, Task... needs) {
            this.id = nextId++;
            this.name = name;
            this.needs.addAll(Arrays.asList(needs));
        }

        @Override public String toString() { return "#" + id + " " + name + (done ? " (done)" : ""); }
    }

    static class Board {
        private final Map<Integer, Task> tasks = new LinkedHashMap<>();

        Task add(Task t) {
            tasks.put(t.id, t);
            return t;
        }

        List<Task> order() throws CycleException {
            List<Task> out = new ArrayList<>();
            Set<Integer> seen = new HashSet<>();
            Deque<Task> path = new ArrayDeque<>();
            for (Task t : tasks.values()) visit(t, seen, path, out);
            return out;
        }

        private void visit(Task t, Set<Integer> seen, Deque<Task> path, List<Task> out) throws CycleException {
            if (path.contains(t)) {
                List<String> names = new ArrayList<>();
                for (Task p : path) names.add(p.name);
                Collections.reverse(names);
                names.add(t.name);
                throw new CycleException(names);
            }
            if (!seen.add(t.id)) return;
            path.push(t);
            for (Task n : t.needs) visit(n, seen, path, out);
            path.pop();
            out.add(t);
        }
    }

    public static void main(String[] args) {
        Board board = new Board();
        Task design = board.add(new Task("design"));
        Task code = board.add(new Task("code", design));
        Task docs = board.add(new Task("docs", design));
        Task ship = board.add(new Task("ship", code, docs));
        try {
            for (Task t : board.order()) {
                t.done = t != ship;
                System.out.println(t);
            }
            design.needs.add(code);
            board.order();
        } catch (CycleException e) {
            System.out.println(e.getMessage() + ", " + e.getPath().size() + " names");
        }
    }
}

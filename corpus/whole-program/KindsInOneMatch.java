import java.util.ArrayList;
import java.util.List;

// Objects of several kinds that change, asked for the kind that they are and then for what only that
// kind has, by the same code in several places.
public class KindsInOneMatch {
    interface Task {
        void run(Board board);

        String shown();
    }

    static class Board {
        final List<Task> waiting = new ArrayList<>();
        final StringBuilder log = new StringBuilder();
        int rounds;

        void add(Task task) {
            waiting.add(task);
        }

        void round() {
            rounds++;
            for (int i = 0; i < waiting.size(); i++) {
                waiting.get(i).run(this);
            }
        }
    }

    static class Counter implements Task {
        private final String name;
        private final int most;
        private int count;
        private Task after;

        Counter(String name, int most) {
            this.name = name;
            this.most = most;
        }

        void then(Task task) {
            after = task;
        }

        @Override
        public void run(Board board) {
            count++;
            board.log.append(name).append(count).append(' ');
            if (count == most && after != null) {
                board.add(after);
            }
        }

        @Override
        public String shown() {
            return name + ":" + count + "/" + most;
        }
    }

    static class Total implements Task {
        private long sum;
        private boolean closed;

        @Override
        public void run(Board board) {
            if (closed) {
                return;
            }
            sum += board.rounds * 10L;
            closed = sum > 60;
        }

        @Override
        public String shown() {
            return "sum " + sum + (closed ? " closed" : "");
        }
    }

    static class Silent implements Task {
        @Override
        public void run(Board board) {
        }

        @Override
        public String shown() {
            return "silent";
        }
    }

    static String kinds(Board board) {
        StringBuilder out = new StringBuilder();
        for (Task task : board.waiting) {
            if (task instanceof Counter) {
                Counter counter = (Counter) task;
                out.append(counter.name.toUpperCase()).append(counter.most - counter.count);
            } else if (task instanceof Total) {
                out.append(((Total) task).sum);
            } else {
                out.append('-');
            }
            out.append(' ');
        }
        return out.toString().trim();
    }

    public static void main(String[] args) {
        Board board = new Board();
        Counter first = new Counter("a", 2);
        Counter second = new Counter("b", 9);
        first.then(second);
        second.then(first);
        board.add(first);
        board.add(new Total());
        board.add(new Silent());
        for (int i = 0; i < 4; i++) {
            board.round();
        }
        System.out.println(board.log.toString().trim());
        for (Task task : board.waiting) {
            System.out.println(task.shown());
        }
        System.out.println(kinds(board));
        System.out.println(first.count + " " + second.count + " " + board.rounds);
    }
}

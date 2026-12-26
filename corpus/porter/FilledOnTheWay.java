import java.util.ArrayList;
import java.util.List;
import java.util.function.Supplier;

/** Objects whose fields get their values from their own methods, or from each of their constructors. */
public class FilledOnTheWay {
    /** Has nothing until it is prepared. */
    static class Buffers {
        int[] cells;
        String title;
        StringBuilder log;
        int rounds;

        void prepare(int n) {
            if (cells == null || cells.length < n) {
                cells = new int[n];
            }
            title = "round " + ++rounds;
            if (log == null) {
                log = new StringBuilder();
            }
        }

        /** Gives up in the middle, but what it needs is there by then. */
        boolean open(int n) {
            title = "open";
            if (n < 0) {
                return false;
            }
            cells = new int[n];
            return true;
        }

        /** What it fills is gone in the end. */
        int drain() {
            try {
                prepare(3);
                return cells.length;
            } finally {
                cells = null;
                log = null;
            }
        }

        /** What it empties is filled in the end. */
        int refill() {
            cells = null;
            try {
                return rounds;
            } finally {
                cells = new int[] {rounds, 7};
            }
        }
    }

    static int sum(Buffers b, int n) {
        b.prepare(n);
        b.cells[n - 1] += n;
        b.log.append(b.title).append(';');
        int sum = 0;
        for (int c : b.cells) {
            sum += c;
        }
        return sum;
    }

    static String state(Buffers b) {
        return (b.cells == null ? "no cells" : b.cells.length + " cells") + ", "
                + (b.log == null ? "no log" : "log " + b.log) + ", " + b.title;
    }

    /** Which of the two is meant is only known once the count is worked out. */
    static class Desk {
        Buffers now = new Buffers();

        int swap() {
            now = new Buffers();
            return 2;
        }

        String use() {
            Buffers old = now;
            now.prepare(swap());
            return state(old) + " / " + state(now);
        }
    }

    /** Each constructor gives it a name, one of them by way of another. */
    static class Label {
        String name;
        String note;
        Label next;

        Label(String name) {
            this.name = name;
            this.note = "of " + name.length();
        }

        Label(int number) {
            this("no " + number);
            next = new Label("after " + number);
        }

        Label(Label other) {
            name = other.name + "'";
            if (other.next != null) {
                note = "again";
            }
        }
    }

    /** Asks what it is before the one that knows has its values. */
    abstract static class Shape {
        final String first;

        Shape() {
            first = describe();
        }

        abstract String describe();
    }

    static class Square extends Shape {
        final String side;

        Square(String side) {
            this.side = side;
        }

        @Override
        String describe() {
            return side == null ? "nothing yet" : "square of " + side;
        }
    }

    /** Can be looked at by others while it is made. */
    static class Member {
        final List<Member> all;
        final String seen;
        final String name;
        final Supplier<String> hello;

        Member(List<Member> all, String name) {
            this.all = all;
            all.add(this);
            this.hello = this::greet;
            this.seen = names(all);
            this.name = name;
        }

        String greet() {
            return "hello " + name;
        }

        static String names(List<Member> all) {
            StringBuilder out = new StringBuilder();
            for (Member m : all) {
                out.append(m.name == null ? "?" : m.name).append(' ');
            }
            return out.toString().trim();
        }
    }

    public static void main(String[] args) {
        Buffers b = new Buffers();
        System.out.println(state(b));
        System.out.println(sum(b, 3) + " " + sum(b, 2) + " " + sum(b, 5) + " " + b.log);
        System.out.println(b.drain() + " " + state(b));
        System.out.println(b.refill() + " " + b.cells[1] + " " + state(b));
        Buffers c = new Buffers();
        System.out.println(c.open(-1) + " " + state(c));
        System.out.println(c.open(4) + " " + c.cells.length + " " + state(c));
        Desk desk = new Desk();
        System.out.println(desk.use());
        for (Label l : List.of(new Label("a"), new Label(7), new Label(new Label(8)), new Label(new Label("b")))) {
            System.out.println(l.name + " " + l.note + " " + (l.next == null ? "last" : l.next.name + l.next.note));
        }
        Square square = new Square("4");
        System.out.println(square.first + ", " + square.describe());
        List<Member> all = new ArrayList<>();
        for (String name : List.of("ann", "bob", "cy")) {
            Member m = new Member(all, name);
            System.out.println(m.seen + ": " + m.hello.get() + " " + m.all.size());
        }
        System.out.println(Member.names(all));
    }
}

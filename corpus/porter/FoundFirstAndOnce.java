import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Deque;
import java.util.List;

/** What an assignment changes a part of is found first, and only once. */
public class FoundFirstAndOnce {
    static class Frame {
        final String name;
        int total;
        String notes = "";
        Frame caller;

        Frame(String name) {
            this.name = name;
        }

        @Override
        public String toString() {
            return name + "=" + total + notes;
        }
    }

    static class Machine {
        private final Deque<Frame> stack = new ArrayDeque<>();
        private final List<Frame> finished = new ArrayList<>();
        private final int[][] tallies = new int[2][4];
        private int asked;

        void call(String name) {
            Frame f = new Frame(name);
            f.caller = stack.peek();
            stack.push(f);
        }

        Frame leave() {
            Frame f = stack.pop();
            finished.add(f);
            return f;
        }

        int next() {
            return ++asked;
        }

        int[] tally(int of) {
            asked += 10;
            return tallies[of % 2];
        }

        /** The frame on top is asked for before the one that is taken off. */
        void giveBack() {
            stack.peek().total += leave().total * 100;
        }

        void work() {
            stack.peek().total++;
            stack.peek().notes += "!" + next();
        }
    }

    static class Link {
        final int value;
        Link next;

        Link(int value) {
            this.value = value;
        }
    }

    static class Chain {
        private Link head;
        private Link tail;
        private Link at;

        void add(int value) {
            Link link = new Link(value);
            if (head == null) {
                head = tail = link;
            } else {
                tail.next = tail = link;
            }
        }

        Link advance() {
            at = at == null ? head : at.next;
            return at;
        }

        int sum() {
            int sum = 0;
            for (Link l = head; l != null; l = l.next) {
                sum = sum * 10 + l.value;
            }
            return sum;
        }
    }

    static void frames() {
        Machine m = new Machine();
        for (String name : List.of("main", "read", "parse")) {
            m.call(name);
            m.work();
        }
        // Each of these takes one frame off, or takes none.
        m.leave().total += m.next();
        System.out.println(m.finished + " " + m.stack);
        m.work();
        m.leave().notes += " done after " + m.next();
        System.out.println(m.finished + " " + m.stack);
        int before = m.leave().total++;
        System.out.println(before + " " + m.finished + " " + m.stack.size());
        m.call("again");
        m.call("inner");
        m.leave().caller.total -= 5;
        System.out.println(m.stack + " " + m.finished.size() + " " + m.asked);
    }

    static void tallies() {
        Machine m = new Machine();
        m.tally(1)[m.next() % 4] += m.next();
        m.tally(0)[2]++;
        m.tally(3)[0] = m.next();
        int last = --m.tally(1)[1];
        System.out.println(Arrays.deepToString(m.tallies) + " " + last + " " + m.asked);
    }

    static void chains() {
        Chain c = new Chain();
        for (int i = 1; i < 5; i++) {
            c.add(i);
        }
        c.advance();
        c.at.next = c.advance().next;
        System.out.println(c.sum() + " " + c.at.value + " " + c.tail.value);
    }

    public static void main(String[] args) {
        Machine m = new Machine();
        m.call("outer");
        m.call("inner");
        m.work();
        // The frame below the top is not the one that gets it: the top one is found first.
        Frame top = m.stack.peek();
        m.giveBack();
        System.out.println(top + " " + m.stack + " " + m.finished);
        frames();
        tallies();
        chains();
        frames();
        tallies();
        chains();
    }
}

import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

/** Methods that give an object which only looks at what they are asked of, or at what they are given. */
public class ViewsThatMethodsGive {
    /** Every few numbers of a row. */
    static final class Steps {
        private final Row row;
        private final int by;
        private int at;

        Steps(Row row, int by) {
            this.row = row;
            this.by = by;
        }

        boolean more() {
            return at < row.numbers.size();
        }

        int take() {
            int found = row.numbers.get(at);
            at += by;
            return found;
        }
    }

    static final class Row implements Iterable<Integer> {
        final List<Integer> numbers = new ArrayList<>();

        void add(int n) {
            numbers.add(n);
        }

        Steps every(int by) {
            return new Steps(this, by);
        }

        /** From the back. */
        @Override
        public Iterator<Integer> iterator() {
            return new Back(numbers);
        }
    }

    static final class Back implements Iterator<Integer> {
        private final List<Integer> numbers;
        private int left;

        Back(List<Integer> numbers) {
            this.numbers = numbers;
            this.left = numbers.size();
        }

        @Override
        public boolean hasNext() {
            return left > 0;
        }

        @Override
        public Integer next() {
            return numbers.get(--left);
        }
    }

    /** The letters of a text between two places. */
    static final class Part {
        private final String text;
        private final int from;
        private final int to;

        Part(String text, int from, int to) {
            this.text = text;
            this.from = from;
            this.to = to;
        }

        Part rest() {
            return new Part(text, from + 1, to);
        }

        boolean isEmpty() {
            return from >= to;
        }

        char first() {
            return text.charAt(from);
        }

        String shown() {
            return text.substring(from, to);
        }
    }

    static Part word(String text, int number) {
        int from = 0;
        for (int i = 0; i < number; i++) {
            from = text.indexOf(' ', from) + 1;
        }
        int to = text.indexOf(' ', from);
        return new Part(text, from, to < 0 ? text.length() : to);
    }

    /** One of two rows, which is known only when it is asked for. */
    static Steps longer(Row a, Row b, int by) {
        return a.numbers.size() >= b.numbers.size() ? a.every(by) : new Steps(b, by);
    }

    static int sum(Steps steps) {
        int sum = 0;
        while (steps.more()) {
            sum += steps.take();
        }
        return sum;
    }

    static int vowels(Part part) {
        int count = 0;
        for (Part p = part; !p.isEmpty(); p = p.rest()) {
            if ("aeiou".indexOf(p.first()) >= 0) {
                count++;
            }
        }
        return count;
    }

    /** A herd that grows while somebody walks along it. */
    static final class Herd {
        final List<Integer> ages = new ArrayList<>();

        Walk walk() {
            return new Walk(this);
        }
    }

    static final class Walk {
        private final Herd herd;
        private int at;

        Walk(Herd herd) {
            this.herd = herd;
        }

        int next() {
            return at < herd.ages.size() ? herd.ages.get(at++) : -1;
        }
    }

    static int met(Herd herd) {
        Walk walk = herd.walk();
        int seen = 0;
        for (int age = walk.next(); age >= 0; age = walk.next()) {
            seen++;
            if (age > 5) {
                herd.ages.add(age / 2);
            }
        }
        return seen;
    }

    public static void main(String[] args) {
        Row row = new Row();
        for (int i = 1; i <= 7; i++) {
            row.add(i * i);
        }
        Row small = new Row();
        small.add(20);
        small.add(3);
        System.out.println(sum(row.every(2)) + " " + sum(row.every(3)));
        System.out.println(sum(longer(row, small, 1)) + " " + sum(longer(small, row, 4)));
        StringBuilder back = new StringBuilder();
        for (int n : row) {
            back.append(n).append(' ');
        }
        System.out.println(back.toString().trim());
        String text = args.length > 0 ? args[0] : "the quiet harbour sleeps";
        for (int i = 0; i < 4; i++) {
            Part part = word(text, i);
            System.out.println(part.shown() + " " + vowels(part) + " " + part.rest().shown());
        }
        Herd herd = new Herd();
        herd.ages.add(20);
        herd.ages.add(3);
        System.out.println(met(herd) + " " + herd.ages + " " + herd.walk().next());
    }
}

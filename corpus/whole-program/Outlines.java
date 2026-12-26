import java.util.AbstractCollection;
import java.util.Collection;
import java.util.Iterator;
import java.util.List;
import java.util.AbstractList;
import java.util.AbstractSet;
import java.util.ArrayList;
import java.util.Set;

/** Classes that give lists of the program's own where their interfaces speak of the library's. */
public class Outlines {
    /** Words that never change. */
    static final class Words extends AbstractList<String> {
        private final String[] words;

        Words(String... words) {
            this.words = words;
        }

        @Override
        public String get(int i) {
            return words[i];
        }

        @Override
        public int size() {
            return words.length;
        }

        String first() {
            return words[0];
        }
    }

    /** Collects words. */
    static final class Pile extends AbstractCollection<String> {
        private String all = "";
        private int count;

        @Override
        public boolean add(String s) {
            all += s + ";";
            count++;
            return true;
        }

        @Override
        public int size() {
            return count;
        }

        @Override
        public Iterator<String> iterator() {
            return new Iterator<>() {
                private int at;

                @Override
                public boolean hasNext() {
                    return at < all.length();
                }

                @Override
                public String next() {
                    int end = all.indexOf(';', at);
                    String s = all.substring(at, end);
                    at = end + 1;
                    return s;
                }
            };
        }
    }

    /** The numbers from one to another. */
    static final class Range extends AbstractSet<Integer> {
        private final int from;
        private final int to;

        Range(int from, int to) {
            this.from = from;
            this.to = to;
        }

        @Override
        public int size() {
            return to - from;
        }

        @Override
        public Iterator<Integer> iterator() {
            return new Iterator<>() {
                private int at = from;

                @Override
                public boolean hasNext() {
                    return at < to;
                }

                @Override
                public Integer next() {
                    return at++;
                }
            };
        }
    }

    interface Part {
        List<String> names();

        Set<Integer> lines();
    }

    static class Chapter implements Part {
        private final Words names;
        private final int length;

        Chapter(int length, String... names) {
            this.names = new Words(names);
            this.length = length;
        }

        @Override
        public Words names() {
            return names;
        }

        @Override
        public Range lines() {
            return new Range(1, length + 1);
        }
    }

    static class Note implements Part {
        @Override
        public List<String> names() {
            return List.of("note");
        }

        @Override
        public Set<Integer> lines() {
            return Set.of(7);
        }
    }

    /** A name that stands for its text. */
    static final class Title implements CharSequence {
        private final String text;

        Title(String text) {
            this.text = text;
        }

        @Override
        public int length() {
            return text.length();
        }

        @Override
        public char charAt(int i) {
            return text.charAt(i);
        }

        @Override
        public CharSequence subSequence(int from, int to) {
            return text.substring(from, to);
        }

        @Override
        public String toString() {
            return text;
        }
    }

    static int letters(CharSequence text) {
        int n = 0;
        for (int i = 0; i < text.length(); i++) {
            if (Character.isLetter(text.charAt(i))) {
                n++;
            }
        }
        return n;
    }

    static int sum(Collection<Integer> all) {
        int sum = 0;
        for (int n : all) {
            sum += n;
        }
        return sum;
    }

    public static void main(String[] args) {
        Chapter first = new Chapter(3, "One", "Two");
        System.out.println(first.names().first() + first.names().size() + " " + first.lines().contains(3));
        List<Part> parts = List.of(first, new Note());
        for (Part p : parts) {
            System.out.println(p.names() + " " + p.lines() + " " + sum(p.lines()));
        }
        Pile pile = new Pile();
        pile.addAll(first.names());
        pile.add("Three");
        List<String> copy = new ArrayList<>(pile);
        System.out.println(copy + " " + pile.contains("Two") + " " + String.join("+", pile) + " " + pile);
        System.out.println(first.names().equals(new Words("One", "Two")) + " " + first.names().indexOf("Two") + " "
                + first.names().subList(1, 2).get(0) + " " + new Range(1, 4).equals(first.lines()));
        Title title = new Title("A tale, again");
        StringBuilder line = new StringBuilder().append(title).append(' ').append(letters(title)).append(letters("a b"));
        System.out.println(line + " " + "A tale, again".contentEquals(title) + " " + String.join("/", title, "x"));
    }
}

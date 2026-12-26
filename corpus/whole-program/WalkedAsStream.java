import java.util.*;
import java.util.stream.*;

/** Things of the program's own to go over, as streams. */
public class WalkedAsStream {
    interface Shelf extends Iterable<String> {
        int room();
    }

    static class Books implements Shelf {
        private final String[] titles;

        Books(String... titles) {
            this.titles = titles;
        }

        @Override
        public int room() {
            return 10 - titles.length;
        }

        @Override
        public Iterator<String> iterator() {
            return new Iterator<>() {
                private int at;

                @Override
                public boolean hasNext() {
                    return at < titles.length;
                }

                @Override
                public String next() {
                    return titles[at++];
                }
            };
        }
    }

    static Iterable<Integer> down(int from) {
        return () -> IntStream.iterate(from, i -> i > 0, i -> i - 1).iterator();
    }

    static List<String> longOnes(Shelf shelf, int least) {
        return StreamSupport.stream(shelf.spliterator(), false).filter(t -> t.length() >= least).collect(Collectors.toList());
    }

    public static void main(String[] args) {
        Shelf shelf = new Books("Emma", "Ulysses", "Dracula", "Ada");
        System.out.println(longOnes(shelf, 5) + " " + shelf.room());
        System.out.println(StreamSupport.stream(down(4).spliterator(), false).map(i -> i * i).toList());
        System.out.println((int) Character.highSurrogate(0x1f600) + " " + (int) Character.lowSurrogate(0x1f600));
    }
}

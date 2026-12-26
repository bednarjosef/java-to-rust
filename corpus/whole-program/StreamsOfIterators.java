import java.util.ArrayDeque;
import java.util.Deque;
import java.util.Iterator;
import java.util.List;
import java.util.NoSuchElementException;
import java.util.Spliterator;
import java.util.Spliterators;
import java.util.stream.Collectors;
import java.util.stream.Stream;
import java.util.stream.StreamSupport;

/** Streams over an iterator of the program's own, which reads as it is asked. */
public class StreamsOfIterators {
    static final class Words implements Iterable<String> {
        private final String text;
        private int at;
        private int read;

        Words(String text) {
            this.text = text;
        }

        private String read() {
            while (at < text.length() && text.charAt(at) == ' ') {
                at++;
            }
            if (at == text.length()) {
                return null;
            }
            int start = at;
            while (at < text.length() && text.charAt(at) != ' ') {
                at++;
            }
            read++;
            return text.substring(start, at);
        }

        @Override
        public Iterator<String> iterator() {
            return new Iterator<>() {
                private String next;

                @Override
                public boolean hasNext() {
                    if (next == null) {
                        next = read();
                    }
                    return next != null;
                }

                @Override
                public String next() {
                    if (!hasNext()) {
                        throw new NoSuchElementException("no more words");
                    }
                    String word = next;
                    next = null;
                    return word;
                }
            };
        }

        Stream<String> stream() {
            return StreamSupport.stream(Spliterators.spliteratorUnknownSize(iterator(), Spliterator.ORDERED), false);
        }

        List<String> all() {
            return stream().collect(Collectors.toList());
        }
    }

    public static void main(String[] args) {
        System.out.println(new Words("  the quick brown  fox ").all());
        Words words = new Words("jumps over the lazy dog");
        System.out.println(words.stream().filter(w -> w.length() > 3).findFirst().orElse("none") + " " + words.read);
        System.out.println(words.stream().map(String::toUpperCase).limit(2).collect(Collectors.joining("-")) + " " + words.read);
        Deque<Integer> numbers = new ArrayDeque<>(List.of(4, 5, 6));
        System.out.println(StreamSupport.stream(numbers.spliterator(), false).mapToInt(n -> n).sum());
        StringBuilder out = new StringBuilder();
        numbers.spliterator().forEachRemaining(n -> out.append(n).append(';'));
        System.out.println(out);
    }
}

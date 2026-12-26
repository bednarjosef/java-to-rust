import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeSet;

/** Methods that take or give a collection of any kind. */
public class AnyCollection {
    static final class Library {
        private final Map<String, Integer> copies = new LinkedHashMap<>();
        private final List<String> wanted = new ArrayList<>();

        void add(String title, int count) {
            copies.merge(title, count, Integer::sum);
        }

        void want(String title) {
            wanted.add(title);
        }

        Iterable<String> titles() {
            return copies.keySet();
        }

        Collection<Integer> counts() {
            return copies.values();
        }

        Collection<String> known(boolean all) {
            if (!all) {
                return wanted;
            }
            return copies.keySet();
        }
    }

    interface Source {
        Collection<String> words();
    }

    static final class Text implements Source {
        private final String text;

        Text(String text) {
            this.text = text;
        }

        @Override
        public Collection<String> words() {
            return List.of(text.split(" "));
        }
    }

    static final class Sorted implements Source {
        private final TreeSet<String> words = new TreeSet<>();

        Sorted(String... words) {
            for (String w : words) {
                this.words.add(w);
            }
        }

        @Override
        public Collection<String> words() {
            return words;
        }
    }

    static int letters(Iterable<String> words) {
        int sum = 0;
        for (String word : words) {
            sum += word.length();
        }
        return sum;
    }

    static String joined(Collection<String> words) {
        return words.size() + ":" + String.join("/", words);
    }

    static Collection<Integer> squares(int n) {
        Collection<Integer> out = new TreeSet<>();
        for (int i = n; i > 0; i--) {
            out.add(i * i % 7);
        }
        return out;
    }

    public static void main(String[] args) {
        Library library = new Library();
        library.add("Emma", 2);
        library.add("Ulysses", 1);
        library.add("Emma", 1);
        library.want("Dracula");
        for (String title : library.titles()) {
            System.out.println(title);
        }
        int all = 0;
        for (int count : library.counts()) {
            all += count;
        }
        System.out.println(all + " " + letters(library.titles()) + " " + letters(library.wanted));
        System.out.println(joined(library.known(true)) + " " + joined(library.known(false)));
        for (Source source : List.of(new Text("one more day"), new Sorted("tea", "ink", "tea"))) {
            System.out.println(joined(source.words()) + " " + letters(source.words()));
        }
        System.out.println(squares(5));
    }
}

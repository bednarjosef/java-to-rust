import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.TreeSet;
import java.util.stream.Collector;
import java.util.stream.Collectors;

public class CollectedOwn {
    static class Words extends HashSet<String> {
        int added;

        @Override
        public boolean add(String word) {
            added++;
            return super.add(word.toLowerCase());
        }

        int letters() {
            return stream().mapToInt(String::length).sum();
        }
    }

    static class Row<T> extends ArrayList<T> {
        Row() {
            super(4);
        }

        T last() {
            return get(size() - 1);
        }

        static <T> Collector<T, ?, Row<T>> collector() {
            return Collectors.toCollection(Row::new);
        }
    }

    public static void main(String[] args) {
        List<String> all = List.of("a", "B", "b", "cc", "CC", "ddd");
        Words words = all.stream().filter(w -> w.length() < 3).collect(Collectors.toCollection(Words::new));
        System.out.println(words.size() + " " + words.added + " " + words.letters() + " " + new TreeSet<>(words));
        Row<String> row = all.stream().map(w -> w + "!").collect(Row.collector());
        Row<Integer> sizes = all.stream().map(String::length).collect(Collectors.toCollection(Row::new));
        System.out.println(row.last() + " " + row + " " + sizes.last() + " " + sizes);
    }
}

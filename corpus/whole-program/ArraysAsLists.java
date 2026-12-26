import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;

// Arrays that the program looks at as lists: what is changed in the one is changed in the other.
public class ArraysAsLists {
    static class Shelf {
        private final String[] titles;
        private final List<String> all;

        Shelf(String... titles) {
            this.titles = titles;
            this.all = Arrays.asList(titles);
        }

        void rename(int at, String title) {
            titles[at] = title;
        }

        String shown() {
            return String.join("/", all) + " " + all.indexOf("atlas");
        }
    }

    static <T> void ends(List<T> list) {
        T first = list.get(0);
        list.set(0, list.get(list.size() - 1));
        list.set(list.size() - 1, first);
    }

    static <T> void smallestFirst(T[] values, Comparator<? super T> order) {
        List<T> list = Arrays.asList(values);
        for (int i = 1; i < list.size(); i++) {
            if (order.compare(list.get(i), list.get(0)) < 0) {
                Collections.swap(list, 0, i);
            }
        }
    }

    static int longest(String[] words) {
        int most = 0;
        for (String word : Arrays.asList(words)) {
            most = Math.max(most, word.length());
        }
        return most;
    }

    public static void main(String[] args) {
        Integer[] numbers = {3, 1, 2};
        Collections.reverse(Arrays.asList(numbers));
        System.out.println(Arrays.toString(numbers));
        Collections.swap(Arrays.asList(numbers), 0, 1);
        System.out.println(Arrays.toString(numbers));
        Arrays.asList(numbers).sort(Comparator.reverseOrder());
        System.out.println(Arrays.toString(numbers) + " " + Arrays.asList(numbers).contains(2));

        String[] words = {"pear", "fig", "banana"};
        ends(Arrays.asList(words));
        System.out.println(String.join(",", words) + " " + longest(words));
        smallestFirst(words, Comparator.comparing(String::length));
        System.out.println(String.join(",", words));

        List<String> copy = new ArrayList<>(Arrays.asList(words));
        copy.add("kiwi");
        words[0] = "plum";
        System.out.println(copy + " " + Arrays.asList(words));

        Shelf shelf = new Shelf("novel", "map", "songs");
        System.out.println(shelf.shown());
        shelf.rename(1, "atlas");
        System.out.println(shelf.shown());
    }
}

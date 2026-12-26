import java.util.Arrays;
import java.util.List;
import java.util.Set;
import java.util.TreeSet;

/** A filter for values of any kind, which asks a value what it is to work out its place. */
public class HashesByKind {
    static class Filter<T> {
        private final boolean[] taken = new boolean[64];

        void put(T value) {
            taken[place(value)] = true;
        }

        boolean mayHave(T value) {
            return taken[place(value)];
        }

        private int place(T value) {
            return Math.floorMod(hash(value), taken.length);
        }

        private int hash(Object value) {
            if (value instanceof int[]) {
                return Arrays.hashCode((int[]) value);
            } else if (value instanceof Object[]) {
                return Arrays.deepHashCode((Object[]) value);
            }
            int sum = 0;
            for (char c : String.valueOf(value).toCharArray()) {
                sum += c;
            }
            return sum;
        }
    }

    public static void main(String[] args) {
        Filter<List<String>> lists = new Filter<>();
        lists.put(Arrays.asList("a", "b"));
        System.out.println(lists.mayHave(List.of("a", "b")) + " " + lists.mayHave(List.of("c")));
        Filter<int[]> arrays = new Filter<>();
        arrays.put(new int[] {1, 2});
        System.out.println(arrays.mayHave(new int[] {1, 2}) + " " + arrays.mayHave(new int[] {7}));
        Filter<Integer> numbers = new Filter<>();
        numbers.put(12);
        System.out.println(numbers.mayHave(12) + " " + numbers.mayHave(13));
        Filter<String[]> words = new Filter<>();
        words.put(new String[] {"x"});
        System.out.println(words.mayHave(new String[] {"x"}) + " " + words.mayHave(new String[] {"y"}));
        Filter<Set<Integer>> sets = new Filter<>();
        sets.put(new TreeSet<>(List.of(3, 1)));
        System.out.println(sets.mayHave(new TreeSet<>(List.of(1, 3))) + " " + sets.mayHave(new TreeSet<>(List.of(2))));
    }
}

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Deque;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Random;
import java.util.TreeSet;
import java.util.function.Function;
import java.util.function.IntBinaryOperator;
import java.util.stream.Collectors;

/** Less common ways to do common things: parts of arrays, copies, numbers made on the way. */
public class PartsOfArrays {
    static int smallest(int... values) {
        int least = values[0];
        for (int v : values) {
            least = Math.min(least, v);
        }
        return least;
    }

    static String joined(String first, Object... rest) {
        return first + rest.length;
    }

    static Optional<Integer> even(int n) {
        return n % 2 == 0 ? Optional.of(n * 10) : Optional.empty();
    }

    @SuppressWarnings("unchecked")
    static List<Integer> turned(ArrayList<Integer> list) {
        ArrayList<Integer> copy = (ArrayList<Integer>) list.clone();
        Collections.reverse(copy);
        copy.set(0, 99);
        return copy;
    }

    public static void main(String[] args) {
        int[] sorted = {9, 2, 4, 6, 8, 1};
        for (int key : new int[] {2, 5, 8, 9}) {
            System.out.print(Arrays.binarySearch(sorted, 1, 5, key) + " " + Arrays.binarySearch(sorted, 0, 0, key) + " ");
        }
        System.out.println();
        String[] names = {"zoe", "bo", "alexander", "kim", "al"};
        Arrays.sort(names, 1, 4, (a, b) -> b.length() - a.length());
        System.out.println(Arrays.toString(names));
        Arrays.sort(names, 0, names.length, Collections.reverseOrder());
        System.out.println(Arrays.toString(names) + " " + Arrays.binarySearch(names, 1, 1, "kim"));

        Random random = new Random(42);
        int size = 3;
        System.out.println(Arrays.toString(random.ints(size + 2, -5, 5).toArray()) + " " + random.nextInt(100));
        System.out.println(random.ints(4, 0, 1000).sum() + " " + random.doubles(3).filter(d -> d > 0.5).count());
        System.out.println(random.ints(2).mapToObj(Integer::toString).collect(Collectors.joining(",")));

        Function<int[], Integer> least = PartsOfArrays::smallest;
        IntBinaryOperator lesser = PartsOfArrays::smallest;
        Function<String, String> alone = PartsOfArrays::joined;
        System.out.println(least.apply(sorted) + " " + lesser.applyAsInt(7, 3) + " " + alone.apply("rest: "));

        System.out.println(List.of(1, 2, 3, 4).stream().map(PartsOfArrays::even).flatMap(Optional::stream).toList());
        System.out.println(even(4).stream().mapToInt(n -> n + 1).sum() + " " + even(3).stream().count());

        ArrayList<Integer> list = new ArrayList<>(List.of(1, 2, 3));
        System.out.println(turned(list) + " " + list);
        Map<String, Integer> ages = new HashMap<>(Map.of("a", 1));
        @SuppressWarnings("unchecked")
        Map<String, Integer> older = (Map<String, Integer>) ((HashMap<String, Integer>) ages).clone();
        older.put("a", 2);
        Deque<Integer> queue = new ArrayDeque<>(List.of(5, 6));
        Deque<Integer> second = ((ArrayDeque<Integer>) queue).clone();
        second.poll();
        System.out.println(ages + " " + older + " " + queue + " " + second);
        List<Integer> cards = new ArrayList<>(List.of(3, 1, 2));
        Collections.shuffle(cards);
        System.out.println(new TreeSet<>(cards));

        System.out.println(Long.parseUnsignedLong("ffffffffffffffff", 16) + " " + Long.parseUnsignedLong("18446744073709551614")
                + " " + Integer.parseUnsignedInt("4294967295") + " " + Integer.parseUnsignedInt("80000000", 16));
        try {
            System.out.println(Integer.parseUnsignedInt("-1"));
        } catch (NumberFormatException e) {
            System.out.println("no such number");
        }
    }
}

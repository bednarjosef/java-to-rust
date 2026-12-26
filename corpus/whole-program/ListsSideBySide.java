import java.util.*;
import java.util.stream.*;

/** Streams over a few lists that go on with the elements of each. */
public class ListsSideBySide {
    static List<Integer> both(List<Integer> first, List<Integer> second) {
        return Stream.of(first, second).flatMap(List::stream).toList();
    }

    static List<String> names(List<String> some, List<String> others, int n) {
        return n > 0 ? names(others, some, n - 1) : Stream.of(some, others).flatMap(l -> l.stream()).collect(Collectors.toList());
    }

    public static void main(String[] args) {
        List<Integer> numbers = new ArrayList<>(List.of(1, 2));
        System.out.println(both(numbers, List.of(3)));
        numbers.add(7);
        System.out.println(both(numbers, numbers));
        System.out.println(names(List.of("a"), List.of("b", "c"), 3));
        System.out.println(Stream.of(List.of(1), List.of(2, 3)).flatMap(List::stream).mapToInt(Integer::intValue).max().getAsInt());
        System.out.println(Stream.of(List.of("x"), List.of("yy", "z")).flatMap(l -> l.stream()).map(String::length).toList());
        System.out.println(Stream.of(new int[] {1, 2}, new int[] {3}).flatMapToInt(Arrays::stream).sum());
        int[][] rows = {{1, 2}, {3, 4}};
        System.out.println(Arrays.stream(rows).flatMapToInt(Arrays::stream).sum() + " " + Arrays.stream(rows).mapToInt(r -> r[0]).sum());
    }
}

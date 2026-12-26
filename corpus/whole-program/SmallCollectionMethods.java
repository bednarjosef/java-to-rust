import java.util.*;
import java.util.function.*;

/** Methods of collections, arrays and objects that few programs call. */
public class SmallCollectionMethods {
    static int[] filled(int size, IntUnaryOperator value) {
        int[] out = new int[size];
        Arrays.setAll(out, value);
        return out;
    }

    static String nameOf(Map<Integer, String> names, int id) {
        return Objects.requireNonNullElseGet(names.get(id), () -> "number " + id);
    }

    public static void main(String[] args) {
        Map<String, Integer> ages = new TreeMap<>();
        ages.put("ann", 30);
        System.out.println(ages.replace("ann", 31) + " " + ages.replace("bob", 1) + " " + ages.replace("ann", 31, 32) + " " + ages.replace("ann", 31, 33));
        System.out.println(ages.remove("ann", 1) + " " + ages + " " + ages.remove("ann", 32) + " " + ages);
        int[] squares = filled(5, i -> i * i);
        int[] others = filled(5, i -> i < 3 ? i * i : 0);
        System.out.println(Arrays.toString(squares) + " " + Arrays.mismatch(squares, others) + " " + Arrays.mismatch(squares, squares));
        Arrays.parallelPrefix(squares, Integer::sum);
        System.out.println(Arrays.toString(squares));
        String[] names = new String[3];
        Arrays.setAll(names, i -> "n" + (3 - i));
        IntFunction<String> longer = i -> "m".repeat(i + 1);
        System.out.println(String.join(" ", names));
        Arrays.setAll(names, longer);
        System.out.println(String.join(" ", names) + " " + Arrays.binarySearch(names, "MM", Comparator.comparing(String::length)));
        System.out.println(nameOf(Map.of(1, "one"), 1) + " " + nameOf(Map.of(1, "one"), 2) + " " + Objects.compare("a", "b", Comparator.reverseOrder()));
        try {
            System.out.println(Objects.checkIndex(4, 5));
            System.out.println(Objects.checkIndex(5, 5));
        } catch (IndexOutOfBoundsException e) {
            System.out.println(e.getMessage());
        }
    }
}

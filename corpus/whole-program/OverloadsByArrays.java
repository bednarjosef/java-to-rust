import java.util.Arrays;
import java.util.List;
import java.util.Objects;
import java.util.stream.IntStream;
import java.util.stream.Stream;

/** Methods of one name that differ in the elements of their arrays, or in which `Item` they take. */
public class OverloadsByArrays {
    static class Shop {
        record Item(String name) {
        }
    }

    static class Store {
        record Item(int shelf) {
        }
    }

    static String show(Shop.Item item) {
        return "shop " + item.name();
    }

    static String show(Store.Item item) {
        return "store " + item.shelf();
    }

    static String show(int[] values) {
        return "ints " + Arrays.toString(values);
    }

    static String show(double[] values) {
        return "doubles " + Arrays.toString(values);
    }

    static <T> String show(T[] values) {
        return "objects " + Arrays.deepToString(values);
    }

    static double[][] padded(double[][] rows, int more) {
        double[][] all = Arrays.copyOf(rows, rows.length + more);
        for (int i = 0; i < more; i++) {
            all[rows.length + i] = new double[] {i + 0.5};
        }
        return all;
    }

    static int longest(String text, int[] marks) {
        int i = 0;
        while (i + marks[i] < text.length() && (long) i + marks[i] < 4L) {
            i++;
        }
        return i;
    }

    static int turned(int by, int length) {
        return Math.floorMod(by, length);
    }

    public static void main(String[] args) {
        System.out.println(show(new Shop.Item("tea")) + ", " + show(new Store.Item(4)));
        System.out.println(show(new int[] {1, 2}) + ", " + show(new double[] {1.5, 2.5}));
        System.out.println(show(new String[] {"a", "b"}) + ", " + show(new double[][] {{0.5}, {1.5, 2.5}}));
        double[][] rows = {{1.5, 2.5}, {3.5, 4.5}};
        System.out.println(show(padded(rows, 2)));
        System.out.println(show(Arrays.copyOf(rows, 1)) + " " + show(Arrays.copyOf(rows, 3)));
        System.out.println(longest("abcdef", new int[] {1, 1, 1, 1, 1, 1}));
        for (int by : new int[] {0, 4, -9}) {
            System.out.print(turned(by, 5) + " ");
        }
        System.out.println();
        System.out.println(Double.compare(5.0, rows[1][1]) > 0);
        List<String> found = Arrays.asList("pear", null, "fig", null, "plum");
        System.out.println(found.stream().filter(x -> x != null).min((a, b) -> a.length() - b.length()).get());
        System.out.println(Stream.of("x", null, "y").filter(Objects::nonNull).count());
        System.out.println(IntStream.iterate(1, i -> ++i).limit(20).filter(i -> 20 % i == 0).sum());
    }
}

import java.util.*;

/** What a comparison finds gets a name and is looked at once, or more often. */
public class SignsOfComparisons {
    record Version(int major, String tag) implements Comparable<Version> {
        @Override public int compareTo(Version o) {
            int c = Integer.compare(major, o.major);
            if (c != 0) return c;
            return tag.compareTo(o.tag);
        }
    }

    static int noted(Version x, Version y) {
        int c = x.compareTo(y);
        if (c < 0) System.out.print("less ");
        else if (c == 0) return 5;
        else System.out.print("more ");
        return c <= 0 ? 1 : 2;
    }

    static String named(double x, double y) {
        int c = Double.compare(x, y);
        if (c > 0) return "greater";
        else if (c < 0) return "less";
        return "equal";
    }

    static int find(String[] sorted, String word) {
        int low = 0, high = sorted.length - 1;
        while (low <= high) {
            int middle = (low + high) / 2;
            int c = word.compareTo(sorted[middle]);
            if (c == 0) return middle;
            if (c < 0) high = middle - 1;
            else low = middle + 1;
        }
        return -1;
    }

    static int unlike(List<String> a, List<String> b) {
        int found = 0;
        for (int i = 0; i < a.size(); i++) {
            int c = a.get(i).compareTo(b.get(i));
            if (c <= 0) continue;
            found++;
        }
        return found;
    }

    static <T extends Comparable<T>> void sort(T[] a) {
        for (int i = 1; i < a.length; i++) {
            T x = a[i];
            int j = i - 1;
            while (j >= 0) {
                int c = a[j].compareTo(x);
                if (c <= 0) break;
                a[j + 1] = a[j];
                j--;
            }
            a[j + 1] = x;
        }
    }

    public static void main(String[] args) {
        Version a = new Version(1, "a"), b = new Version(1, "b"), c = new Version(2, "a");
        System.out.println(noted(a, b) + " " + noted(c, b) + " " + noted(c, c));
        System.out.println(named(1, 2) + " " + named(2, 1) + " " + named(1, 1));
        String[] words = {"ape", "bee", "cat", "dog"};
        System.out.println(find(words, "cat") + " " + find(words, "ape") + " " + find(words, "cow"));
        System.out.println(unlike(List.of("a", "z", "m"), List.of("b", "y", "m")));
        Integer[] numbers = {5, 3, 9, 1};
        sort(numbers);
        String[] letters = {"q", "b", "z"};
        sort(letters);
        System.out.println(Arrays.toString(numbers) + " " + String.join(",", letters));
    }
}

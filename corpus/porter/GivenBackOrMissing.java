import java.util.Arrays;

/** Methods that give back what they were given, also where that is nothing. */
public class GivenBackOrMissing {
    static class Tally {
        private final int[] counts = {3, 1};
        private int steps;
    }

    static int[] sorted(int[] items) {
        if (items == null || items.length < 2) {
            return items;
        }
        for (int i = 1; i < items.length; i++) {
            int item = items[i];
            int j = i - 1;
            while (j >= 0 && items[j] > item) {
                items[j + 1] = items[j];
                j--;
            }
            items[j + 1] = item;
        }
        return items;
    }

    static String initial(String name) {
        if (name == null || name.isEmpty() || name.charAt(0) == '-') {
            return name;
        }
        return name.substring(0, 1);
    }

    static Tally stepped(Tally tally, int most) {
        if (tally == null || tally.steps >= most) {
            return tally;
        } else if (tally.counts[0] > 4) {
            tally.counts[1] = 0;
            return tally;
        }
        tally.steps++;
        tally.counts[0]++;
        return tally;
    }

    static void show(int[] expected, int[] actual) {
        System.out.println(Arrays.equals(expected, actual) + " " + Arrays.toString(actual));
    }

    public static void main(String[] args) {
        int[] items = {5, 3, 8, 6};
        show(new int[] {3, 5, 6, 8}, sorted(items));
        show(null, sorted(null));
        show(new int[] {4}, sorted(new int[] {4}));
        System.out.println(items[0]);

        System.out.println(initial("Ada") + " " + initial(null) + " '" + initial("") + "' " + initial("-x"));

        Tally tally = new Tally();
        for (int i = 0; i < 5; i++) {
            Tally same = stepped(tally, 3);
            System.out.println(same.steps + " " + tally.counts[0] + " " + same.counts[1]);
        }
        System.out.println(stepped(null, 3) == null);
    }
}

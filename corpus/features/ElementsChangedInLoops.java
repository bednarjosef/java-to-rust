/** Loops over positions that change the elements there, and overloads that differ in their types. */
public class ElementsChangedInLoops {
    private final int[] counts = new int[6];
    private int added;

    void add(int n) {
        for (int i = 0; i < counts.length; i++) {
            counts[i] += n + i;
            added += n;
        }
    }

    static void half(int[] items, int limit) {
        for (int i = 0; i < items.length; i++) {
            if (items[i] > limit) {
                items[i] = items[i] / 2;
            }
        }
    }

    static void sums(int[] items, int[] from) {
        for (int i = 0; i < items.length; i++) {
            items[i] = from[i] + (i > 0 ? items[i - 1] : 0);
        }
    }

    static void marks(char[] items, String[] names) {
        for (int i = 0; i < items.length; i++) {
            items[i] = Character.toUpperCase(items[i]);
            names[i] = names[i] + items[i];
        }
    }

    static void sort(int[] items) {
        for (int i = 0; i < items.length; i++) {
            for (int j = i + 1; j < items.length; j++) {
                if (items[j] < items[i]) {
                    int kept = items[i];
                    items[i] = items[j];
                    items[j] = kept;
                }
            }
        }
    }

    static void sort(String[] items) {
        for (int i = 0; i < items.length; i++) {
            for (int j = i + 1; j < items.length; j++) {
                if (items[j].compareTo(items[i]) < 0) {
                    String kept = items[i];
                    items[i] = items[j];
                    items[j] = kept;
                }
            }
        }
    }

    static int kind(char c) {
        return switch (c) {
            case '0', '1', '2', '3', '4', '5', '6', '7', '8', '9' -> 1;
            case 'a', 'e', 'i', 'o', 'u' -> 2;
            case '+', '-' -> 3;
            default -> 0;
        };
    }

    public static void main(String[] args) {
        ElementsChangedInLoops all = new ElementsChangedInLoops();
        all.add(3);
        all.add(-1);
        half(all.counts, 6);
        int[] sums = new int[6];
        sums(sums, all.counts);
        for (int i = 0; i < sums.length; i++) {
            System.out.print(sums[i] + (i < 5 ? " " : "\n"));
        }
        System.out.println(all.added);
        char[] letters = {'a', 'b'};
        String[] names = {"x", "w"};
        marks(letters, names);
        sort(names);
        sort(sums);
        System.out.println(names[0] + names[1] + letters[1] + sums[0]);
        System.out.println(kind('5') + " " + kind('e') + " " + kind('+') + " " + kind('?'));
    }
}

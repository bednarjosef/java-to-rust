import java.util.Arrays;
import java.util.LinkedList;
import java.util.List;
import java.util.ListIterator;

/** Each new height goes before the first one that is not larger, found by an iterator that takes a step back. */
public class PlacedBetween {
    static class Row {
        private final LinkedList<Integer> heights = new LinkedList<>();
        private int lowest = Integer.MAX_VALUE;

        void add(int height) {
            boolean added = false;
            ListIterator<Integer> it = heights.listIterator();
            while (it.hasNext()) {
                int other = it.next();
                if (height > other) {
                    it.previous();
                    it.add(height);
                    added = true;
                    break;
                } else if (height == other) {
                    throw new IllegalArgumentException("there is one of " + height + " already");
                }
            }
            if (!added) {
                heights.add(height);
                lowest = height;
            }
        }
    }

    public static void main(String[] args) {
        Row row = new Row();
        for (int height : List.of(3, 8, 5, 1, 9, 2)) {
            row.add(height);
        }
        System.out.println(row.heights + ", at least " + row.lowest);
        try {
            row.add(5);
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        int[] all = row.heights.stream().mapToInt(Integer::intValue).toArray();
        System.out.println(Arrays.stream(all).sum());
    }
}

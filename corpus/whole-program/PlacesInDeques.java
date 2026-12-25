import java.util.LinkedList;
import java.util.List;
import java.util.Objects;

/** Lists that are queues too, asked for places that they may not have. */
public class PlacesInDeques {
    interface Order {
        int compare(int i, int j);
    }

    static Order order(LinkedList<Integer> list) {
        Objects.requireNonNull(list, "a list is needed");
        return (i, j) -> list.get(i) - list.get(j);
    }

    static void set(LinkedList<Integer> list, int i, int value) {
        try {
            list.set(i, value);
            System.out.println(list);
        } catch (IndexOutOfBoundsException e) {
            System.out.println("no " + i);
        }
    }

    public static void main(String[] args) {
        LinkedList<Integer> list = new LinkedList<>(List.of(4, 2, 8));
        list.addFirst(6);
        Order order = order(list);
        int[][] pairs = {{0, 1}, {1, 2}, {3, 9}, {2, 3}};
        for (int[] pair : pairs) {
            try {
                System.out.println(Integer.signum(order.compare(pair[0], pair[1])));
            } catch (IndexOutOfBoundsException e) {
                System.out.println("no pair " + pair[0] + " " + pair[1]);
            }
        }
        set(list, 2, 5);
        set(list, 5, 5);
    }
}

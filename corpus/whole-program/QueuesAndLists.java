import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedList;
import java.util.List;
import java.util.Objects;

/** Lists of several kinds, which are the same if the same is in them. */
public class QueuesAndLists {
    static List<Integer> downFrom(int n) {
        LinkedList<Integer> out = new LinkedList<>();
        for (int i = 0; i < n; i++) {
            out.addFirst(i);
        }
        return out;
    }

    static List<Integer> upTo(int n) {
        List<Integer> out = new ArrayList<>();
        for (int i = 0; i < n; i++) {
            out.add(i);
        }
        return out;
    }

    static <T> void check(T expected, T actual) {
        System.out.println(Objects.equals(expected, actual) + ": " + expected + " and " + actual);
    }

    public static void main(String[] args) {
        check(Collections.emptyList(), downFrom(0));
        check(List.of(2, 1, 0), downFrom(3));
        check(upTo(1), downFrom(1));
        check(upTo(2), downFrom(2));
        List<Integer> down = downFrom(4);
        System.out.println(down.equals(List.of(3, 2, 1, 0)) + " " + List.of(3).equals(down) + " " + !upTo(4).equals(down));
    }
}

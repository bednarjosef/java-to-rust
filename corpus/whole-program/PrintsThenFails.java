import java.util.ArrayList;
import java.util.List;

/** Prints much, catches a failure on the way, and ends with one that nothing catches. */
public class PrintsThenFails {
    static int half(int n) {
        if (n % 2 != 0) {
            throw new IllegalArgumentException("odd: " + n);
        }
        return n / 2;
    }

    static int count(List<Integer> seen) {
        int n = 12_000;
        for (int i = 0; i < n; i++) {
            System.out.println("line " + i + " of " + n);
            seen.add(i);
        }
        System.out.print("counted ");
        return seen.size();
    }

    public static void main(String[] args) {
        List<Integer> seen = new ArrayList<>();
        System.out.println("total " + count(seen));
        System.out.println();
        for (int i = 4; i < 7; i++) {
            try {
                System.out.print(i + ": ");
                System.out.println(half(i));
            } catch (IllegalArgumentException e) {
                System.err.println("on the side");
                System.out.println(e.getMessage());
            }
        }
        System.out.printf("%d and no end of the line", seen.get(4999));
        half(seen.get(4999));
    }
}

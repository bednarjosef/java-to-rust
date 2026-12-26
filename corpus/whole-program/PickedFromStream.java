import java.util.ArrayList;
import java.util.List;
import java.util.Random;

/** Numbers that are picked at random, where only the size of the pick can be wrong. */
public class PickedFromStream {
    static List<Integer> pick(int[] stream, int size) {
        if (size > stream.length) {
            throw new IllegalArgumentException("there are only " + stream.length);
        }
        List<Integer> picked = new ArrayList<>(size);
        Random random = new Random(size);
        for (int i = 0; i < stream.length; i++) {
            if (i < size) {
                picked.add(stream[i]);
            } else {
                int at = random.nextInt(i + 1);
                if (at < size) {
                    picked.set(at, stream[i]);
                }
            }
        }
        return picked;
    }

    public static void main(String[] args) {
        int[] numbers = {1, 2, 3, 4, 5, 6, 7, 8};
        for (int size : new int[] {0, 3, 8, 9}) {
            try {
                List<Integer> picked = pick(numbers, size);
                boolean known = picked.stream().allMatch(n -> n >= 1 && n <= 8);
                System.out.println(picked.size() + " " + known + " " + picked.stream().distinct().count());
            } catch (IllegalArgumentException e) {
                System.out.println(e.getMessage());
            }
        }
    }
}

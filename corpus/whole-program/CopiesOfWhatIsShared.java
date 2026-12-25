import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Arrays that several places have, their copies, and copies that are cut to a length. */
public class CopiesOfWhatIsShared {
    /** The places of the greatest numbers, the least place first. */
    static int[] greatest(double[] numbers, int most) {
        int[] places = new int[numbers.length];
        for (int i = 0; i < numbers.length; i++) {
            places[i] = i;
        }
        int[] found = new int[most];
        int left = numbers.length;
        for (int step = 1; step <= most; step++) {
            int best = 0;
            for (int i = 0; i < left; i++) {
                if (numbers[places[i]] > numbers[places[best]]) {
                    best = i;
                }
            }
            found[step - 1] = places[best];
            places[best] = places[--left];
        }
        int[] result = Arrays.copyOf(found, most - 1);
        Arrays.sort(result);
        return result;
    }

    static void same(int[] one, int[] other) {
        System.out.println((one == other || Arrays.equals(one, other)) + " " + Arrays.toString(other));
    }

    static void check(double[] numbers) {
        double[] copy = numbers.clone();
        same(new int[] {1, 2}, greatest(numbers, 3));
        System.out.println(Arrays.equals(copy, numbers) + " " + numbers.length);
        numbers[0] += numbers[numbers.length - 1];
        System.out.println(Arrays.equals(copy, numbers) + " " + Arrays.toString(numbers));
    }

    public static void main(String[] args) {
        double[] numbers = {1.5, 7, 4.5, 2};
        List<double[]> all = new ArrayList<>();
        all.add(numbers);
        all.add(new double[] {3, 2, 1});
        numbers[3] = 5;
        for (double[] each : all) {
            check(each);
        }
        System.out.println(numbers[0]);
        int[] none = {-1};
        same(none, greatest(numbers, 2));
        same(none, none);
    }
}

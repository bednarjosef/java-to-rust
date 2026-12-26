import java.util.Arrays;
import java.util.List;

/** Arrays that are put together from one stretch after the other, and some that only look like it. */
public class ArraysInStretches {
    static int[] with(int[] numbers, int more) {
        int[] all = Arrays.copyOf(numbers, numbers.length + 1);
        all[numbers.length] = more;
        return all;
    }

    static String[] with(String[] names, String name) {
        String[] all = new String[names.length + 1];
        System.arraycopy(names, 0, all, 0, names.length);
        all[all.length - 1] = name;
        return all;
    }

    static int[] both(int[] a, int[] b) {
        int[] all = new int[a.length + b.length];
        int at = 0;
        for (int x : a) {
            all[at++] = x;
        }
        for (int x : b) {
            all[at++] = x;
        }
        return all;
    }

    static int[] without(int[] numbers, int index) {
        int[] rest = new int[numbers.length - 1];
        System.arraycopy(numbers, 0, rest, 0, index);
        System.arraycopy(numbers, index + 1, rest, index, numbers.length - index - 1);
        return rest;
    }

    static int[] merged(int[] numbers, int low, int middle, int high) {
        int before = middle - low + 1;
        int after = high - middle;
        int[] left = new int[before];
        int[] right = new int[after];
        for (int i = 0; i < before; i++) {
            left[i] = numbers[low + i];
        }
        for (int i = 0; i < after; i++) {
            right[i] = numbers[middle + 1 + i];
        }
        int[] all = new int[before + after];
        int i = 0;
        int j = 0;
        for (int k = 0; k < all.length; k++) {
            all[k] = j == after || i < before && left[i] <= right[j] ? left[i++] : right[j++];
        }
        return all;
    }

    static byte[] framed(byte[] body) {
        byte[] frame = new byte[body.length + 3];
        frame[0] = 2;
        frame[1] = (byte) body.length;
        for (int i = 0; i < body.length; i++) {
            frame[i + 2] = body[i];
        }
        frame[frame.length - 1] = 3;
        return frame;
    }

    static String[] command(String program, List<String> options) {
        String[] command = new String[1 + options.size()];
        command[0] = program;
        for (int i = 0; i < options.size(); i++) {
            command[i + 1] = options.get(i);
        }
        return command;
    }

    static int[] turned(int[] numbers) {
        int[] turned = new int[numbers.length];
        for (int i = 0; i < numbers.length; i++) {
            turned[numbers.length - 1 - i] = numbers[i];
        }
        return turned;
    }

    static double[] solved(double p, double q) {
        double root = Math.sqrt(p * p / 4 - q);
        double[] both = new double[2];
        both[0] = -p / 2 - root;
        both[1] = -p / 2 + root;
        return both;
    }

    /** The first and the last place stay empty. */
    static int[] padded(int[] numbers) {
        int[] padded = new int[numbers.length + 2];
        for (int i = 0; i < numbers.length; i++) {
            padded[i + 1] = numbers[i];
        }
        return padded;
    }

    /** The second loop starts before the end of the first. */
    static int[] covered(int[] a, int[] b) {
        int[] all = new int[a.length + b.length];
        for (int i = 0; i < a.length; i++) {
            all[i] = a[i];
        }
        for (int i = 0; i < b.length; i++) {
            all[a.length - 1 + i] = b[i];
        }
        return all;
    }

    /** The loop does not run for a number below 0, and then nothing stands in the first places. */
    static int[] shifted(int[] numbers, int by) {
        int[] shifted = new int[numbers.length];
        for (int i = 0; i < by; i++) {
            shifted[i] = -1;
        }
        for (int i = Math.max(by, 0); i < numbers.length; i++) {
            shifted[i] = numbers[i - Math.max(by, 0)];
        }
        return shifted;
    }

    /** What is read there was changed on the way. */
    static int[] changed(int[] numbers) {
        int[] all = new int[numbers.length + 1];
        numbers[0] = 40;
        all[0] = numbers[0]++;
        System.arraycopy(numbers, 0, all, 1, numbers.length);
        return all;
    }

    public static void main(String[] args) {
        int[] numbers = {5, 2, 8, 1, 9};
        System.out.println(Arrays.toString(with(numbers, 7)) + " " + Arrays.toString(both(numbers, new int[] {3})));
        System.out.println(Arrays.toString(with(new String[] {"a", "b"}, "c")) + " "
            + String.join("-", with(new String[0], "alone")));
        for (int i : new int[] {0, 2, 4}) {
            System.out.println(Arrays.toString(without(numbers, i)));
        }
        System.out.println(Arrays.toString(merged(new int[] {0, 3, 6, 2, 4, 5}, 1, 2, 5)));
        System.out.println(Arrays.toString(framed(new byte[] {7, 8})) + " " + Arrays.toString(framed(new byte[0])));
        System.out.println(String.join(" ", command("ls", List.of("-l", "/tmp"))));
        System.out.println(Arrays.toString(turned(numbers)) + " " + Arrays.toString(solved(-5, 6)));
        System.out.println(Arrays.toString(padded(numbers)) + " " + Arrays.toString(covered(numbers, new int[] {3, 4})));
        System.out.println(Arrays.toString(shifted(numbers, 2)) + " " + Arrays.toString(shifted(numbers, -1)));
        System.out.println(Arrays.toString(changed(numbers)) + " " + numbers[0]);
        System.out.println(numbers.length + " " + with(numbers, 7).length);
    }
}

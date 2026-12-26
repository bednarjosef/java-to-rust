import java.lang.reflect.Array;
import java.util.Arrays;

public class JoinedParts {
    @SuppressWarnings("unchecked")
    static <T> T[] joined(T[] a, T... b) {
        T[] all = (T[]) Array.newInstance(a.getClass().getComponentType(), a.length + b.length);
        System.arraycopy(a, 0, all, 0, a.length);
        System.arraycopy(b, 0, all, a.length, b.length);
        return all;
    }

    static int[] plain(int[] array, int index) {
        int length = array.length;
        int[] result = new int[length - 1];
        System.arraycopy(array, 0, result, 0, index);
        if (index < length - 1) {
            System.arraycopy(array, index + 1, result, index, length - index - 1);
        }
        return result;
    }

    static int[] unguarded(int[] array, int index) {
        int length = array.length;
        int[] result = new int[length - 1];
        System.arraycopy(array, 0, result, 0, index);
        System.arraycopy(array, index + 1, result, index, length - index - 1);
        return result;
    }

    public static void main(String[] args) {
        System.out.println(Arrays.toString(joined(new String[] {"x", "y"}, "z", "w")));
        System.out.println(Arrays.toString(joined(new String[] {"x", "y"}, args)));
        System.out.println(Arrays.toString(plain(new int[] {1, 2, 3}, args.length)));
        System.out.println(Arrays.toString(plain(new int[] {1, 2, 3}, 2)));
        System.out.println(Arrays.toString(unguarded(new int[] {1, 2, 3}, args.length)));
        System.out.println(Arrays.toString(unguarded(new int[] {1, 2, 3}, 2)));
    }
}

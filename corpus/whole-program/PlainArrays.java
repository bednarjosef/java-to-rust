import java.lang.reflect.Array;
import java.util.Arrays;

/** Methods for arrays of every kind, as libraries have them. */
public class PlainArrays {
    static int length(Object array) {
        return array != null ? Array.getLength(array) : 0;
    }

    static boolean isEmpty(Object value) {
        if (value == null) {
            return true;
        }
        if (value instanceof CharSequence) {
            return ((CharSequence) value).length() == 0;
        }
        if (value.getClass().isArray()) {
            return Array.getLength(value) == 0;
        }
        return false;
    }

    private static Object remove(Object array, int index) {
        int length = length(array);
        if (index < 0 || index >= length) {
            throw new IndexOutOfBoundsException("Index: " + index + ", Length: " + length);
        }
        Object result = Array.newInstance(array.getClass().getComponentType(), length - 1);
        System.arraycopy(array, 0, result, 0, index);
        if (index < length - 1) {
            System.arraycopy(array, index + 1, result, index, length - index - 1);
        }
        return result;
    }

    static int[] remove(int[] array, int index) {
        return (int[]) remove((Object) array, index);
    }

    @SuppressWarnings("unchecked")
    static <T> T[] remove(T[] array, int index) {
        return (T[]) remove((Object) array, index);
    }

    @SuppressWarnings("unchecked")
    static <T> T[] joined(T[] a, T... b) {
        Class<?> kind = a.getClass().getComponentType();
        T[] all = (T[]) Array.newInstance(kind, a.length + b.length);
        System.arraycopy(a, 0, all, 0, a.length);
        try {
            System.arraycopy(b, 0, all, a.length, b.length);
        } catch (ArrayStoreException e) {
            Class<?> other = b.getClass().getComponentType();
            if (!kind.isAssignableFrom(other)) {
                throw new IllegalArgumentException("Cannot store " + other.getName() + " in an array of " + kind.getName(), e);
            }
            throw e;
        }
        return all;
    }

    public static void main(String[] args) {
        System.out.println(Arrays.toString(remove(new int[] {3, 1, 4, 1, 5}, 2)));
        System.out.println(Arrays.toString(remove(new String[] {"a", "b", "c"}, 0)));
        System.out.println(Arrays.toString(joined(new String[] {"x", "y"}, "z", "w")));
        System.out.println(isEmpty(new int[0]) + " " + isEmpty("") + " " + isEmpty(new String[] {"a"}) + " " + isEmpty("b"));
        try {
            remove(new int[] {1}, 1);
        } catch (IndexOutOfBoundsException e) {
            System.out.println(e.getMessage());
        }
    }
}

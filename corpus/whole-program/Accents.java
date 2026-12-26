import java.lang.reflect.Array;
import java.text.Normalizer;
import java.util.Arrays;
import java.util.regex.Pattern;

/** Texts without their accents, and arrays of any kind that grow and shrink. */
public class Accents {
    private static final Pattern MARKS = Pattern.compile("\\p{InCombiningDiacriticalMarks}+");

    static String plain(String s) {
        StringBuilder apart = new StringBuilder(Normalizer.normalize(s, Normalizer.Form.NFD));
        return MARKS.matcher(apart).replaceAll("");
    }

    static int size(Object array) { return array == null ? 0 : Array.getLength(array); }

    private static Object grown(Object array, Class<?> type) {
        if (array != null) {
            int n = Array.getLength(array);
            Object out = Array.newInstance(array.getClass().getComponentType(), n + 1);
            System.arraycopy(array, 0, out, 0, n);
            return out;
        }
        return Array.newInstance(type, 1);
    }

    static int[] add(int[] array, int x) {
        int[] out = (int[]) grown(array, Integer.TYPE);
        out[out.length - 1] = x;
        return out;
    }

    static char[] add(char[] array, char x) {
        char[] out = (char[]) grown(array, Character.TYPE);
        out[out.length - 1] = x;
        return out;
    }

    private static Object without(Object array, int at) {
        int n = size(array);
        if (at < 0 || at >= n) throw new IndexOutOfBoundsException("Index: " + at + ", Length: " + n);
        Object out = Array.newInstance(array.getClass().getComponentType(), n - 1);
        System.arraycopy(array, 0, out, 0, at);
        if (at < n - 1) System.arraycopy(array, at + 1, out, at, n - at - 1);
        return out;
    }

    static int[] remove(int[] array, int at) { return (int[]) without(array, at); }

    @SuppressWarnings("unchecked")
    static <T> T[] array(Class<T> type, int n) { return (T[]) Array.newInstance(type, n); }

    @SuppressWarnings("unchecked")
    static <T> Class<T> part(T[] array) { return array == null ? null : (Class<T>) array.getClass().getComponentType(); }

    @SafeVarargs
    static <T> T[] all(T[] a, T... b) {
        Class<T> type = part(a);
        T[] out = array(type, a.length + b.length);
        System.arraycopy(a, 0, out, 0, a.length);
        System.arraycopy(b, 0, out, a.length, b.length);
        return out;
    }

    public static void main(String[] args) {
        for (String s : new String[] {"Crème brûlée", "Ünïcödé", "plain"}) System.out.println(plain(s) + " " + s.length());
        int[] numbers = null;
        for (int i = 1; i < 6; i++) numbers = add(numbers, i * i);
        System.out.println(Arrays.toString(numbers) + " " + size(numbers));
        numbers = remove(remove(numbers, 4), 1);
        System.out.println(Arrays.toString(numbers) + " " + size(null));
        char[] letters = add(add(new char[] {'a'}, 'b'), 'c');
        System.out.println(new String(letters));
        System.out.println(String.join("-", all(new String[] {"x", "y"}, "z")));
        try {
            remove(numbers, 7);
        } catch (IndexOutOfBoundsException e) {
            System.out.println(e.getMessage());
        }
    }
}

package library.java.util;

import java.util.Arrays;
import java.util.Comparator;
import java.util.function.IntBinaryOperator;
import java.util.function.IntFunction;
import java.util.function.IntToDoubleFunction;
import java.util.function.IntToLongFunction;
import java.util.function.IntUnaryOperator;

/** Methods of {@code java.util.Arrays}. */
public final class ArraysMethods {
    private ArraysMethods() {}

    public static void setAll(int[] items, IntUnaryOperator value) {
        for (int i = 0; i < items.length; i++) {
            items[i] = value.applyAsInt(i);
        }
    }

    public static void setAll(long[] items, IntToLongFunction value) {
        for (int i = 0; i < items.length; i++) {
            items[i] = value.applyAsLong(i);
        }
    }

    public static void setAll(double[] items, IntToDoubleFunction value) {
        for (int i = 0; i < items.length; i++) {
            items[i] = value.applyAsDouble(i);
        }
    }

    public static <T> void setAll(T[] items, IntFunction<? extends T> value) {
        for (int i = 0; i < items.length; i++) {
            items[i] = value.apply(i);
        }
    }

    /** Puts together each element and all before it. */
    public static void parallelPrefix(int[] items, IntBinaryOperator together) {
        for (int i = 1; i < items.length; i++) {
            items[i] = together.applyAsInt(items[i - 1], items[i]);
        }
    }

    /** The first place where the arrays are not the same, or -1. */
    public static int mismatch(int[] a, int[] b) {
        int length = Math.min(a.length, b.length);
        for (int i = 0; i < length; i++) {
            if (a[i] != b[i]) {
                return i;
            }
        }
        return a.length == b.length ? -1 : length;
    }

    /** Where the element is in a sorted array, or, counted from -1 downwards, where it would go. */
    public static <T> int binarySearch(T[] items, T item, Comparator<? super T> order) {
        int low = 0;
        int high = items.length - 1;
        while (low <= high) {
            int middle = (low + high) / 2;
            int found = order.compare(items[middle], item);
            if (found == 0) {
                return middle;
            }
            if (found < 0) {
                low = middle + 1;
            } else {
                high = middle - 1;
            }
        }
        return -low - 1;
    }

    /** Which of the arrays comes first in a dictionary. */
    public static int compare(int[] a, int[] b) {
        int i = mismatch(a, b);
        return i < 0 ? 0 : i < a.length && i < b.length ? Integer.compare(a[i], b[i]) : a.length - b.length;
    }

    public static boolean equals(int[] a, int from, int to, int[] b, int start, int end) {
        return Arrays.equals(Arrays.copyOfRange(a, from, to), Arrays.copyOfRange(b, start, end));
    }

    public static int mismatch(long[] a, long[] b) {
        int length = Math.min(a.length, b.length);
        for (int i = 0; i < length; i++) {
            if (a[i] != b[i]) {
                return i;
            }
        }
        return a.length == b.length ? -1 : length;
    }

    /** Which of the arrays comes first in a dictionary. */
    public static int compare(long[] a, long[] b) {
        int i = mismatch(a, b);
        return i < 0 ? 0 : i < a.length && i < b.length ? Long.compare(a[i], b[i]) : a.length - b.length;
    }

    public static boolean equals(long[] a, int from, int to, long[] b, int start, int end) {
        return Arrays.equals(Arrays.copyOfRange(a, from, to), Arrays.copyOfRange(b, start, end));
    }

    public static int mismatch(char[] a, char[] b) {
        int length = Math.min(a.length, b.length);
        for (int i = 0; i < length; i++) {
            if (a[i] != b[i]) {
                return i;
            }
        }
        return a.length == b.length ? -1 : length;
    }

    /** Which of the arrays comes first in a dictionary. */
    public static int compare(char[] a, char[] b) {
        int i = mismatch(a, b);
        return i < 0 ? 0 : i < a.length && i < b.length ? Character.compare(a[i], b[i]) : a.length - b.length;
    }

    public static boolean equals(char[] a, int from, int to, char[] b, int start, int end) {
        return Arrays.equals(Arrays.copyOfRange(a, from, to), Arrays.copyOfRange(b, start, end));
    }

    public static int mismatch(byte[] a, byte[] b) {
        int length = Math.min(a.length, b.length);
        for (int i = 0; i < length; i++) {
            if (a[i] != b[i]) {
                return i;
            }
        }
        return a.length == b.length ? -1 : length;
    }

    /** Which of the arrays comes first in a dictionary. */
    public static int compare(byte[] a, byte[] b) {
        int i = mismatch(a, b);
        return i < 0 ? 0 : i < a.length && i < b.length ? Byte.compare(a[i], b[i]) : a.length - b.length;
    }

    public static boolean equals(byte[] a, int from, int to, byte[] b, int start, int end) {
        return Arrays.equals(Arrays.copyOfRange(a, from, to), Arrays.copyOfRange(b, start, end));
    }

    public static int mismatch(double[] a, double[] b) {
        int length = Math.min(a.length, b.length);
        for (int i = 0; i < length; i++) {
            if (Double.compare(a[i], b[i]) != 0) {
                return i;
            }
        }
        return a.length == b.length ? -1 : length;
    }

    /** Which of the arrays comes first in a dictionary. */
    public static int compare(double[] a, double[] b) {
        int i = mismatch(a, b);
        return i < 0 ? 0 : i < a.length && i < b.length ? Double.compare(a[i], b[i]) : a.length - b.length;
    }

    public static boolean equals(double[] a, int from, int to, double[] b, int start, int end) {
        return Arrays.equals(Arrays.copyOfRange(a, from, to), Arrays.copyOfRange(b, start, end));
    }
}

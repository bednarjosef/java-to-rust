import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Loops that go through what is left of a list, or that count up a variable of their own. */
public class RestOfAMerge {
    static int[] merged(int[] a, int[] b) {
        int[] all = new int[a.length + b.length];
        int i = 0, j = 0, k = 0;
        while (i < a.length && j < b.length) {
            if (a[i] <= b[j]) {
                all[k++] = a[i++];
            } else {
                all[k++] = b[j++];
            }
        }
        while (i < a.length) {
            all[k++] = a[i++];
        }
        while (j < b.length) {
            all[k] = b[j];
            j++;
            k++;
        }
        return all;
    }

    static List<String> merged(List<String> a, List<String> b) {
        List<String> all = new ArrayList<>();
        int i = 0;
        int j = 0;
        while (i < a.size() && j < b.size()) {
            all.add(a.get(i).compareTo(b.get(j)) <= 0 ? a.get(i++) : b.get(j++));
        }
        while (i < a.size()) {
            all.add(a.get(i));
            i++;
        }
        while (j < b.size()) {
            all.add(b.get(j++));
        }
        return all;
    }

    static void sort(int[] a, int from, int to, int[] room) {
        if (from >= to) {
            return;
        }
        int mid = from + (to - from) / 2;
        sort(a, from, mid, room);
        sort(a, mid + 1, to, room);
        int i = from;
        int j = mid + 1;
        int k = from;
        while (i <= mid && j <= to) {
            room[k++] = a[i] <= a[j] ? a[i++] : a[j++];
        }
        while (i <= mid) {
            room[k++] = a[i++];
        }
        while (j <= to) {
            room[k++] = a[j++];
        }
        for (int p = from; p <= to; p++) {
            a[p] = room[p];
        }
    }

    static void zerosLast(int[] a) {
        int at = 0;
        for (int n : a) {
            if (n != 0) {
                a[at++] = n;
            }
        }
        while (at < a.length) {
            a[at++] = 0;
        }
    }

    /** The first position can be behind the end. */
    static int sumFrom(int[] a, int from) {
        int sum = 0;
        for (int i = from; i < a.length; i++) {
            sum += a[i];
        }
        return sum;
    }

    /** Some rounds do not count. */
    static int skipping(int[] a, int least) {
        int found = 0;
        int i = 0;
        while (i < a.length) {
            if (a[i] < least) {
                i += 2;
                continue;
            }
            found += a[i];
            i++;
        }
        return found;
    }

    /** The list grows while the loop runs. */
    static List<Integer> grown(int most) {
        List<Integer> list = new ArrayList<>(List.of(1));
        int i = 0;
        while (i < list.size()) {
            int n = list.get(i);
            if (n * 2 < most) {
                list.add(n * 2);
            }
            i++;
        }
        return list;
    }

    /** The variable is asked for after the loop. */
    static int firstOf(String text, char c) {
        int i = 0;
        while (i < text.length()) {
            if (text.charAt(i) == c) {
                break;
            }
            i++;
        }
        return i;
    }

    static int digits(String text, int from) {
        int found = 0;
        while (from < text.length()) {
            if (Character.isDigit(text.charAt(from))) {
                found++;
            }
            from++;
        }
        return found;
    }

    public static void main(String[] args) {
        System.out.println(Arrays.toString(merged(new int[] {1, 4, 9}, new int[] {2, 3, 10, 11})));
        System.out.println(Arrays.toString(merged(new int[] {5, 6}, new int[] {})));
        System.out.println(merged(List.of("b", "d", "e"), List.of("a", "c")));
        int[] a = {4, 1, 3, 9, 2, 7};
        sort(a, 0, a.length - 1, new int[a.length]);
        System.out.println(Arrays.toString(a));
        int[] z = {4, 0, 3, 0, 2};
        zerosLast(z);
        System.out.println(Arrays.toString(z));
        System.out.println(sumFrom(a, 2) + " " + sumFrom(a, 6) + " " + sumFrom(a, 9));
        System.out.println(skipping(a, 3) + " " + grown(20));
        System.out.println(firstOf("abc", 'c') + " " + firstOf("abc", 'x'));
        System.out.println(digits("a1b22", 0) + " " + digits("a1b22", 4) + " " + digits("a1", 7));
    }
}

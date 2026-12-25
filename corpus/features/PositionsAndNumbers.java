import java.util.ArrayList;
import java.util.List;

/** Numbers that are positions all the time, and others that look alike but go below zero or wrap. */
public class PositionsAndNumbers {
    static int[] heap = new int[16];
    static int size;

    static void swap(int a, int b) {
        int t = heap[a];
        heap[a] = heap[b];
        heap[b] = t;
    }

    static void push(int v) {
        int i = size++;
        heap[i] = v;
        while (i > 0) {
            int parent = (i - 1) / 2;
            if (heap[parent] <= heap[i]) break;
            swap(i, parent);
            i = parent;
        }
    }

    static int pop() {
        int top = heap[0];
        heap[0] = heap[--size];
        int i = 0;
        while (true) {
            int left = 2 * i + 1;
            int right = left + 1;
            int smallest = i;
            if (left < size && heap[left] < heap[smallest]) smallest = left;
            if (right < size && heap[right] < heap[smallest]) smallest = right;
            if (smallest == i) return top;
            swap(i, smallest);
            i = smallest;
        }
    }

    /** The place of the value, or a negative number that says where it would go. */
    static int search(int[] sorted, int value) {
        int low = 0;
        int high = sorted.length - 1;
        while (low <= high) {
            int mid = low + (high - low) / 2;
            if (sorted[mid] < value) low = mid + 1;
            else if (sorted[mid] > value) high = mid - 1;
            else return mid;
        }
        return -(low + 1);
    }

    static void insertionSort(int[] a) {
        for (int i = 1; i < a.length; i++) {
            int v = a[i];
            int j = i - 1;
            while (j >= 0 && a[j] > v) {
                a[j + 1] = a[j];
                j--;
            }
            a[j + 1] = v;
        }
    }

    static List<Integer> primes(int n) {
        boolean[] composite = new boolean[n + 1];
        List<Integer> found = new ArrayList<>();
        for (int i = 2; i <= n; i++) {
            if (composite[i]) continue;
            found.add(i);
            for (int j = i * i; j <= n; j += i) composite[j] = true;
        }
        return found;
    }

    /** The guard no longer holds once the number has changed. */
    static int afterChange(int[] a, int i) {
        int seen = 0;
        if (i > 0) {
            i -= 2;
            seen = i - 1;
        }
        return i >= 0 ? a[i] + seen : seen;
    }

    /** The guard is about another number. */
    static int otherGuard(int i, int k) {
        int d = 0;
        if (k > 0) d = i - 1;
        return d;
    }

    static int hash(String s) {
        int h = 7;
        for (int i = 0; i < s.length(); i++) h = h * 31 + s.charAt(i);
        return h;
    }

    /** A sum of numbers that are never negative, but too large for an int. */
    static int wrapping(int rounds) {
        int sum = 1;
        for (int i = 0; i < rounds; i++) sum += sum;
        return sum;
    }

    static int stepsBack(String s) {
        int depth = 0;
        int lowest = 0;
        for (int i = 0; i < s.length(); i++) {
            if (s.charAt(i) == '(') depth++;
            else depth--;
            if (depth < lowest) lowest = depth;
        }
        return lowest;
    }

    static int stack(String s) {
        int[] values = new int[s.length()];
        int top = 0;
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c >= '0' && c <= '9') {
                values[top++] = c - '0';
            } else if (top >= 2) {
                int b = values[--top];
                int a = values[--top];
                values[top++] = c == '+' ? a + b : c == '-' ? a - b : a * b;
            }
        }
        return top > 0 ? values[top - 1] : -1;
    }

    static String backwards(String s) {
        StringBuilder out = new StringBuilder();
        for (int i = s.length() - 1; i >= 0; i--) out.append(s.charAt(i));
        for (int i = s.length(); i > 0; i -= 2) out.append(s.charAt(i - 1));
        return out.toString();
    }

    static int pairs(int[] a, int target) {
        int left = 0;
        int right = a.length - 1;
        int n = 0;
        while (left < right) {
            int sum = a[left] + a[right];
            if (sum == target) n++;
            if (sum < target) left++;
            else right--;
        }
        return n;
    }

    static int modulo(int[] a, int start, int step) {
        int at = start;
        int sum = 0;
        for (int i = 0; i < 5; i++) {
            sum = sum * 10 + a[at];
            at = (at + step) % a.length;
        }
        return sum;
    }

    public static void main(String[] args) {
        int[] values = {5, 3, 9, 1, 7, 2, 8};
        for (int v : values) push(v);
        StringBuilder order = new StringBuilder();
        while (size > 0) order.append(pop()).append(' ');
        System.out.println(order.toString().trim());

        insertionSort(values);
        for (int v : new int[] {0, 1, 4, 7, 9, 10}) System.out.print(search(values, v) + " ");
        System.out.println();
        System.out.println(search(new int[0], 3));

        System.out.println(primes(50));
        System.out.println(afterChange(values, 1) + " " + afterChange(values, 3) + " " + afterChange(values, 0));
        System.out.println(otherGuard(0, 1) + " " + otherGuard(Integer.MIN_VALUE, 1) + " " + otherGuard(3, 0));
        System.out.println(hash("positions and numbers"));
        System.out.println(wrapping(30) + " " + wrapping(31) + " " + wrapping(32));
        System.out.println(stepsBack("())))(("));
        System.out.println(stack("34+5*2-") + " " + stack("12-") + " " + stack("+"));
        System.out.println(backwards("positions"));
        System.out.println(pairs(values, 10) + " " + pairs(new int[0], 1));
        System.out.println(modulo(values, 2, 3));
    }
}

import java.util.*;

public class OneBeforeTheFirst {
    static void sort(int[] a) {
        for (int i = 1; i < a.length; i++) {
            int x = a[i];
            int j = i - 1;
            while (j >= 0 && a[j] > x) {
                a[j + 1] = a[j];
                j--;
            }
            a[j + 1] = x;
        }
    }

    static int find(int[] a, int x) {
        int low = 0;
        int high = a.length - 1;
        while (low <= high) {
            int mid = (low + high) >>> 1;
            if (a[mid] < x) {
                low = mid + 1;
            } else if (a[mid] > x) {
                high = mid - 1;
            } else {
                return mid;
            }
        }
        return -(low + 1);
    }

    static int part(int[] a, int low, int high) {
        int x = a[high];
        int i = low - 1;
        for (int j = low; j < high; j++) {
            if (a[j] <= x) {
                i++;
                int t = a[i];
                a[i] = a[j];
                a[j] = t;
            }
        }
        int t = a[i + 1];
        a[i + 1] = a[high];
        a[high] = t;
        return i + 1;
    }

    static void quick(int[] a, int low, int high) {
        if (low < high) {
            int p = part(a, low, high);
            quick(a, low, p - 1);
            quick(a, p + 1, high);
        }
    }

    static class Stack {
        private final int[] all;
        private int top = -1;

        Stack(int room) {
            all = new int[room];
        }

        boolean push(int n) {
            if (top == all.length - 1) {
                return false;
            }
            all[++top] = n;
            return true;
        }

        int pop() {
            if (top < 0) {
                throw new NoSuchElementException("nothing there");
            }
            return all[top--];
        }

        int size() {
            return top + 1;
        }

        int peek() {
            return top == -1 ? Integer.MIN_VALUE : all[top];
        }
    }

    static String withoutEnd(String s) {
        int end = s.length() - 1;
        while (end >= 0 && s.charAt(end) == ' ') {
            end--;
        }
        return s.substring(0, end + 1);
    }

    static String reversed(String s) {
        StringBuilder out = new StringBuilder();
        for (int i = s.length() - 1; i >= 0; i--) {
            out.append(s.charAt(i));
        }
        return out.toString();
    }

    static String added(String a, String b) {
        StringBuilder out = new StringBuilder();
        int i = a.length() - 1;
        int j = b.length() - 1;
        int carry = 0;
        while (i >= 0 || j >= 0 || carry > 0) {
            int sum = carry;
            if (i >= 0) {
                sum += a.charAt(i--) - '0';
            }
            if (j >= 0) {
                sum += b.charAt(j--) - '0';
            }
            out.append((char) ('0' + sum % 10));
            carry = sum / 10;
        }
        return out.reverse().toString();
    }

    /** Here -1 says that there is none, and is no position. */
    static int lastOf(int[] a, int x) {
        int found = -1;
        for (int i = 0; i < a.length; i++) {
            if (a[i] == x) {
                found = i;
            }
        }
        return found;
    }

    /** The number compared with is any at all. */
    static int downTo(int[] a, int key) {
        int j = a.length - 1;
        int rounds = 0;
        while (j >= 0 && j != key) {
            rounds += a[j];
            j--;
        }
        return j * 1000 + rounds;
    }

    public static void main(String[] args) {
        int[][] all = {{}, {7}, {2, 1}, {5, 3, 9, -1, 5, 0}, {3, 3, 3}, {Integer.MAX_VALUE, Integer.MIN_VALUE, 0, -1}};
        for (int[] a : all) {
            int[] b = a.clone();
            sort(b);
            int[] c = a.clone();
            quick(c, 0, c.length - 1);
            System.out.println(Arrays.toString(b) + " " + Arrays.equals(b, c));
            for (int x : new int[] {-1, 0, 5, 8, Integer.MAX_VALUE, Integer.MIN_VALUE}) {
                System.out.print(find(b, x) + ":" + lastOf(a, x) + " ");
            }
            System.out.println();
            System.out.println(downTo(a, -1) + " " + downTo(a, 1) + " " + downTo(a, Integer.MAX_VALUE) + " "
                + downTo(a, Integer.MIN_VALUE));
        }
        for (int room : new int[] {0, 1, 3}) {
            Stack s = new Stack(room);
            System.out.print(s.size() + " " + s.peek() + ":");
            for (int i = 1; i <= 4; i++) {
                System.out.print(" " + s.push(i * i) + " " + s.size() + " " + s.peek());
            }
            System.out.println();
            try {
                while (true) {
                    System.out.print(s.pop() + " ");
                }
            } catch (NoSuchElementException e) {
                System.out.println(e.getMessage() + " " + s.size());
            }
        }
        for (String s : new String[] {"", " ", "a", "a b  ", "   "}) {
            System.out.println("[" + withoutEnd(s) + "][" + reversed(s) + "]");
        }
        System.out.println(added("999", "1") + " " + added("", "") + " " + added("5", "") + " " + added("12", "3456"));
    }
}

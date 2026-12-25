/** Tests of several things at once for whether they are there. */
public class BothOrNeither {
    static int distance(String a, String b) {
        if (a == null || b == null) {
            throw new IllegalArgumentException("nothing to compare");
        }
        return Math.abs(a.length() - b.length());
    }

    static int[] first(int[] values, String name, int n) {
        if (values == null || name == null || n < 0 || values.length < n) {
            return new int[0];
        }
        int[] out = new int[n];
        for (int i = 0; i < n; i++) {
            out[i] = values[i] + name.length();
        }
        return out;
    }

    static class Node {
        final int value;
        Node next;

        Node(int value, Node next) {
            this.value = value;
            this.next = next;
        }
    }

    static boolean same(Node a, Node b) {
        if (a == null || b == null) {
            return a == b;
        }
        return a.value == b.value && same(a.next, b.next);
    }

    static char last(String s, int n) {
        if (s == null || n == 0) {
            return '-';
        }
        return s.charAt(n - 1);
    }

    public static void main(String[] args) {
        System.out.println(distance("abc", "z") + " " + distance("a", "wxyz"));
        System.out.println(first(new int[] {1, 2, 3}, "ab", 2)[1] + " " + first(null, "", 1).length + " "
            + first(new int[] {1}, null, 1).length + " " + first(new int[] {1}, "", 2).length);
        Node one = new Node(1, new Node(2, null));
        Node other = new Node(1, new Node(2, null));
        System.out.println(same(one, other) + " " + same(one, new Node(1, null)) + " " + same(null, one));
        System.out.println(last(null, 2) + " " + last("abc", 2) + " " + last("abc", 0));
        for (int i = 0; i < 2; i++) {
            try {
                distance(i == 0 ? "s" : null, i == 0 ? null : "t");
            } catch (IllegalArgumentException e) {
                System.out.println(e.getMessage());
            }
        }
    }
}

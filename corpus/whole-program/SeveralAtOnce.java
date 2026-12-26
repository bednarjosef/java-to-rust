import java.util.*;
/** One value for several places, some of them elements. */
public class SeveralAtOnce {
    static class Node { int v; Node next, prev; Node(int v) { this.v = v; } }
    int lo, hi; int[] data = new int[4]; String name, title;
    static int count, total;
    Node first, last;
    void reset() { lo = hi = 0; data[0] = data[1] = lo + 2; name = title = "none"; count = total = 5; }
    void add(int v) {
        Node n = new Node(v);
        if (last == null) { first = last = n; }
        else { last = last.next = n; }
    }
    public static void main(String[] args) {
        SeveralAtOnce b = new SeveralAtOnce();
        b.reset();
        int x, y;
        x = y = b.data[1];
        double[][] m = new double[2][2];
        m[0][0] = m[1][1] = 1;
        m[0][1] = m[1][0] = m[0][0] + 1;
        b.add(1); b.add(2); b.add(3);
        int s = 0;
        for (Node n = b.first; n != null; n = n.next) s = s * 10 + n.v;
        System.out.println(x + " " + y + " " + b.data[0] + " " + b.name + b.title + " " + count + total + " " + s + " " + b.last.v);
        System.out.println(Arrays.toString(m[0]) + Arrays.toString(m[1]));
        int i = 0;
        int[] a = new int[3];
        a[i] = i = 2;
        System.out.println(Arrays.toString(a) + i);
        boolean ok;
        if (ok = (s > 100)) System.out.println("ok " + ok);
        int k;
        while ((k = s % 10) > 1) { s /= 10; System.out.println(k); }
        char c;
        String t = "ab;c";
        int p = 0;
        while (p < t.length() && (c = t.charAt(p)) != ';') { System.out.print(c); p++; }
        System.out.println();
    }
}

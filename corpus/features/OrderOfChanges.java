/** The order in which the parts of an expression are worked out, where one changes what another reads. */
public class OrderOfChanges {
    static int total = 5;
    int size = 1;
    String name = "a";

    static int raise() {
        total += 10;
        return 1;
    }

    int grow() {
        size *= 3;
        return size;
    }

    static int shrink(int[] a) {
        a[0] = 100;
        return 1;
    }

    static int three(int a, int b, int c) {
        return a * 100 + b * 10 + c;
    }

    public static void main(String[] args) {
        int i = 1;
        i += i++ + i++;
        System.out.println(i + " " + i++ + " " + i + " " + ++i + " " + i);
        System.out.printf("%d %d %d %5d|%n", i, i++, i, i -= 3);
        System.out.println(three(i, i++, ++i) + " " + three(i--, i, i--));
        total += raise();
        total -= raise() + raise();
        System.out.println(total);
        OrderOfChanges o = new OrderOfChanges();
        o.size += o.grow();
        o.size += o.grow() + o.size;
        System.out.println(o.size + " " + o.grow() + " " + o.size);
        int[] a = {1, 2, 3, 4};
        a[0] += shrink(a);
        System.out.println(a[0]);
        int k = 1;
        a[k] *= k = 2;
        a[k] = (k = 0) + 7;
        System.out.println(a[0] + " " + a[1] + " " + a[2] + " " + a[3] + " " + k);
        a[k++] = a[k] + k++;
        System.out.println(a[0] + " " + k);
        double d = 0.5;
        d += d++ * 2 + d--;
        System.out.println(d + " " + d-- + " " + d);
        long big = 1L << 40;
        big ^= big++ >> 1;
        System.out.println(big);
        byte b = 100;
        b += b++ + 60;
        System.out.println(b);
        b += 200.7;
        System.out.println(b);
        char c = 'b';
        c += c++ - 'a';
        System.out.println(c + " " + c++ + " " + c);
        boolean t = true;
        t &= t = false;
        System.out.println(t);
        String s = "x";
        System.out.println(s + " " + (s = "z") + " " + s);
        int len = a.length;
        for (int n = 0; n < len; n++) {
            a[n] += a[n] - a[(n + 1) % len];
        }
        System.out.println(a[0] + " " + a[3]);
        System.out.println((byte) 300.7 + " " + (short) 1e9 + " " + (byte) -1e20 + " " + (char) 98.6 + " " + (int) 3e10 + " " + (long) -1e30);
    }
}

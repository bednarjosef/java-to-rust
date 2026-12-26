import java.util.*;
/** Objects that a method puts together, and objects that lead to others. */
public class PutTogetherByMethods {
    static class Point { int x, y; Point move(int dx) { x += dx; return this; } Point plus(Point o) { Point p = new Point(); p.x = x + o.x; p.y = y + o.y; return p; } }
    static class Node { int v; Node next; List<Node> kids = new ArrayList<>(); }
    static class Shape { Point at = new Point(); String name; Point[] corners = new Point[2]; }
    static class Base { int id; int[] data = new int[2]; Base() { id = 1; init(); } void init() { data[0] = 1; } }
    static class Sub extends Base { int more; Sub() { super(); more = data[0] + id; data[1] = 5; } void init() { data[0] = 10; } }
    static Node chain(int n) { Node head = null; for (int i = 0; i < n; i++) { Node x = new Node(); x.v = i; x.next = head; head = x; } return head; }
    static Shape shape(String name) { Shape s = new Shape(); s.name = name; s.at.x = 3; s.corners[0] = s.at; s.corners[1] = new Point(); return s; }
    static void shift(Point p) { p.x += 100; }
    static void fill(int[] a, int v) { for (int i = 0; i < a.length; i++) a[i] = v; }
    public static void main(String[] args) {
        Node h = chain(4);
        Node second = h.next;
        second.v = 50;
        h.kids.add(second); h.kids.add(second);
        h.kids.get(0).v = 60;
        int sum = 0;
        for (Node n = h; n != null; n = n.next) sum += n.v;
        System.out.println(sum + " " + h.kids.get(1).v);
        Shape s = shape("a"), t = s;
        t.at.y = 9;
        s.corners[0].x = 1;
        System.out.println(s.at.x + " " + s.at.y + " " + s.corners[0].y);
        Point p = new Point(), q = p.move(2);
        q.x++;
        p.move(1);
        System.out.println(p.x + " " + q.x);
        Point r = p.plus(q);
        shift(r);
        Point[] ps = {r, r, p};
        System.out.println(ps[0].x + " " + ps[1].x + " " + ps[2].x);
        shift(ps[0]);
        System.out.println(ps[1].x + " " + r.x);
        Sub b = new Sub();
        Base[] bases = {b, b, new Base()};
        fill(bases[1].data, 3);
        System.out.println(b.more + " " + bases[0].data[0] + bases[2].data[0] + " " + b.id);
        Point cur = new Point();
        List<Point> all = new ArrayList<>();
        for (int i = 0; i < 3; i++) { cur.x = i; all.add(cur); cur = new Point(); cur.y = i; }
        all.add(cur);
        StringBuilder sb = new StringBuilder();
        for (Point a : all) sb.append(a.x).append(a.y).append(' ');
        System.out.println(sb);
    }
}

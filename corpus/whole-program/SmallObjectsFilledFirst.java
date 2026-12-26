import java.util.*;
/** Small objects that methods change before anybody else has them. */
public class SmallObjectsFilledFirst {
    static class Point { int x, y; Point() {} Point(int x, int y) { this.x = x; this.y = y; } void move(int dx, int dy) { x += dx; y += dy; } void flip() { int t = x; x = y; y = t; } int len() { return Math.abs(x) + Math.abs(y); } }
    static class Tally { int[] counts = new int[3]; int all; void see(int n) { counts[n % 3]++; all++; } Tally twice() { Tally t = new Tally(); for (int i = 0; i < 3; i++) { t.counts[i] = counts[i] * 2; t.all += t.counts[i]; } return t; } }
    static class Range { int lo, hi; boolean empty; }
    static void shift(Point p, int by) { p.x += by; p.move(by, 1); }
    static Point start(int n) { Point p = new Point(n, 0); shift(p, 2); p.flip(); return p; }
    static Range range(int[] of) { Range r = new Range(); if (of.length == 0) { r.empty = true; return r; } r.lo = r.hi = of[0]; for (int v : of) { r.lo = Math.min(r.lo, v); if (v > r.hi) r.hi = v; } return r; }
    static void widen(Range r, int by) { r.lo -= by; r.hi += by; }
    public static void main(String[] args) {
        Point a = start(4);
        Point[] ps = {a, a, new Point(1, 1)};
        Point b = new Point(ps[0].x, ps[1].y);
        b.move(1, 1); shift(b, 10);
        List<Point> all = new ArrayList<>(List.of(a, b, b));
        all.add(b);
        int sum = 0;
        for (Point p : all) sum += p.len();
        System.out.println(sum + " " + all.size() + " " + a.x + "," + a.y + " " + b.x + "," + b.y);
        Tally t = new Tally();
        for (int i = 0; i < 7; i++) t.see(i);
        Tally u = t.twice();
        Tally[] ts = {t, u, u};
        System.out.println(ts[1].all + " " + ts[2].counts[0] + " " + ts[0].counts[0] + t.all);
        Range r = range(new int[] {3, 9, -2}), none = range(new int[0]);
        widen(r, 1);
        Map<String, Range> named = new TreeMap<>();
        named.put("r", r); named.put("again", r); named.put("none", none);
        for (Map.Entry<String, Range> e : named.entrySet()) System.out.println(e.getKey() + " " + e.getValue().lo + ".." + e.getValue().hi + " " + e.getValue().empty);
    }
}

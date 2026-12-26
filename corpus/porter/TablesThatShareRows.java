import java.util.*;
import java.util.stream.*;
/** The same with maps, iterators and rows that go from one table into another. */
public class TablesThatShareRows {
    static class Box { List<Integer> items = new ArrayList<>(); int sum; Box add(int n) { items.add(n); sum += n; return this; } List<Integer> view() { return items; } }
    static class Counter implements Iterator<Integer> { int at; int end; Counter(int end) { this.end = end; } public boolean hasNext() { return at < end; } public Integer next() { return at++; } }
    static class Table { Map<String, List<String>> all = new TreeMap<>(); void put(String k, String v) { all.computeIfAbsent(k, x -> new ArrayList<>()).add(v); } }
    static class Named implements Comparable<Named> { String name; int asked; Named(String n) { name = n; } public int compareTo(Named o) { asked++; return name.compareTo(o.name); } }

    static Table table(String... words) { Table t = new Table(); for (String w : words) t.put(w.substring(0, 1), w); return t; }
    static int[][] rows(int n) { int[][] r = new int[n][]; for (int i = 0; i < n; i++) { int[] x = new int[i + 1]; x[i] = i; r[i] = x; } return r; }
    static int[][] same(int n) { int[][] r = new int[n][]; int[] x = new int[2]; for (int i = 0; i < n; i++) { x[0] = i; r[i] = x; } return r; }

    public static void main(String[] args) {
        Box b = new Box().add(1).add(2);
        List<Integer> v = b.view();
        b.add(3);
        System.out.println(v + " " + b.sum);
        Box c = new Box();
        c.add(4);
        Box[] boxes = {c, c};
        System.out.println(boxes[0].sum + boxes[1].sum);
        Counter n = new Counter(3);
        Counter m = n;
        while (n.hasNext()) System.out.print(n.next() + " ");
        System.out.println(m.at);
        Table t = table("ab", "ac", "b");
        Map<String, List<String>> all = t.all;
        List<String> as = all.get("a");
        t.put("a", "ad");
        System.out.println(as + " " + all);
        Table[] ts = {t, t};
        ts[0].put("z", "zz");
        System.out.println(ts[1].all.size());
        int[][] r = rows(3), s = same(3);
        r[2][0] = 5;
        int[][] w = {r[2], r[2]};
        w[0][1] = 8;
        System.out.println(Arrays.deepToString(r) + Arrays.deepToString(s) + Arrays.deepToString(w));
        List<int[]> list = new ArrayList<>();
        for (int[] x : r) list.add(x);
        list.get(0)[0] = 42;
        System.out.println(r[0][0]);
        int[][] copied = Arrays.copyOf(r, 2);
        copied[1][0] = 6;
        System.out.println(r[1][0]);
        List<List<Integer>> nested = new ArrayList<>();
        for (int i = 0; i < 2; i++) nested.add(new ArrayList<>());
        List<List<Integer>> again = new ArrayList<>(nested);
        again.get(0).add(1);
        nested.get(0).add(2);
        System.out.println(nested + " " + again);
        Named x = new Named("x"), y = new Named("y");
        List<Named> sorted = new ArrayList<>(List.of(y, x));
        Collections.sort(sorted);
        System.out.println(sorted.get(0).name + (x.asked + y.asked > 0));
        List<int[]> streamed = Arrays.stream(r).collect(Collectors.toList());
        streamed.get(2)[2] = 99;
        System.out.println(r[2][2]);
        int[][] filled = new int[2][];
        Arrays.fill(filled, new int[2]);
        filled[0][0] = 1;
        System.out.println(filled[1][0]);
    }
}

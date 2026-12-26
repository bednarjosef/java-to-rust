import java.util.*;
import java.util.function.*;
/** Objects and tables that two places hold while something changes them. */
public class HeldByTwoWhileChanged {
    static class Cell { int n; String name = "c"; Cell() {} Cell(int n) { this.n = n; } void up() { n++; } Cell with(int k) { Cell c = new Cell(); c.n = k; return c; } }
    static class Grid {
        int[][] rows;
        Grid(int n) { rows = new int[n][n]; }
        Grid(int[][] rows) { this.rows = rows; }
        int[] row(int i) { return rows[i]; }
        void set(int i, int j, int v) { rows[i][j] = v; }
        Grid copy() { Grid g = new Grid(rows.length); for (int i = 0; i < rows.length; i++) g.rows[i] = rows[i].clone(); return g; }
        Grid shallow() { Grid g = new Grid(rows.length); for (int i = 0; i < rows.length; i++) g.rows[i] = rows[i]; return g; }
        Grid cloned() { return new Grid(rows.clone()); }
        public String toString() { return Arrays.deepToString(rows); }
    }
    static class Holder { Grid grid; Cell cell; List<Cell> all = new ArrayList<>(); }
    static class Later { Runnable r; int hits; Later() { r = () -> hits++; } }
    static class Leaks { static List<Leaks> made = new ArrayList<>(); int v; Leaks() { made.add(this); } }

    static Cell kept;
    static Cell make(int n) { Cell c = new Cell(); c.n = n; kept = c; return c; }
    static Cell fresh(int n) { Cell c = new Cell(); c.n = n; return c; }

    public static void main(String[] args) {
        // Changed after it was put into a list.
        List<Cell> cells = new ArrayList<>();
        Cell a = new Cell(1);
        cells.add(a); cells.add(a);
        a.n = 7;
        System.out.println(cells.get(0).n + cells.get(1).n);
        // A grid whose rows another one has.
        Grid g = new Grid(2);
        g.set(0, 0, 5);
        Grid s = g.shallow();
        s.rows[0][1] = 9;
        Grid c = g.copy();
        c.rows[0][0] = 1;
        Grid d = g.cloned();
        d.rows[1][1] = 4;
        System.out.println(g + " " + s + " " + c + " " + d);
        // A row that was read out.
        Grid h = new Grid(2);
        int[] row = h.rows[0];
        h.rows[0][0] = 3;
        int[] other = h.row(1);
        h.set(1, 1, 8);
        System.out.println(row[0] + " " + other[1]);
        // One row in two places.
        int[][] two = new int[2][];
        int[] shared = {1, 2};
        two[0] = shared; two[1] = shared;
        Grid t = new Grid(two);
        Grid u = new Grid(two);
        t.rows[0][0] = 10;
        System.out.println(t + " " + u);
        // A method keeps it.
        Cell m = make(3);
        m.n = 4;
        System.out.println(kept.n + " " + m.n);
        // New from a method, changed, then held twice.
        Cell f = fresh(5);
        f.n = 6;
        Cell[] twice = {f, f};
        System.out.println(twice[0].n + twice[1].n);
        // In a loop, the same one each time.
        Cell one = new Cell();
        List<Cell> seen = new ArrayList<>();
        for (int i = 0; i < 3; i++) { one.n = i; seen.add(one); }
        System.out.println(seen.get(0).n + " " + seen.get(2).n);
        // In a loop, a new one each time.
        seen.clear();
        for (int i = 0; i < 3; i++) { Cell x = new Cell(); x.n = i; seen.add(x); seen.add(x); }
        System.out.println(seen.get(0).n + " " + seen.get(5).n);
        // Through a method that changes it, after somebody else has it.
        Holder p = new Holder();
        p.cell = f;
        f.up();
        System.out.println(p.cell.n + " " + f.n);
        Holder q = new Holder();
        q.grid = g; q.all.add(f); p.all = q.all;
        q.all.add(new Cell(2));
        g.set(1, 0, 77);
        System.out.println(q.grid + " " + p.all.size());
        // A function that keeps the object.
        Later l = new Later();
        l.r.run(); l.r.run();
        System.out.println(l.hits);
        Leaks k = new Leaks();
        k.v = 5;
        System.out.println(Leaks.made.get(0).v);
        // A function that is made before the change.
        Cell z = new Cell();
        IntSupplier read = () -> z.n;
        z.n = 12;
        System.out.println(read.getAsInt());
    }
}

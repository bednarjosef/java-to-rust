import java.util.*;

public class PickedOnce {
    interface Water { int depth(int col, int row); }
    record Unit(int id, int side) {}

    static int once(List<Unit> units, boolean unique, int start, int times) {
        List<Unit> left = unique ? new ArrayList<>() : null;
        int sum = 0;
        for (int i = 0; i < times; i++) {
            Unit hit = null;
            for (Unit u : units) {
                if ((left == null || !left.contains(u)) && (hit == null || u.id() < hit.id()) && u.id() >= start) { hit = u; }
            }
            if (hit == null) { break; }
            if (left != null && !left.isEmpty()) {
                int k = left.indexOf(hit);
                if (k >= 0) { left.remove(k); }
            }
            if (left != null) { left.add(hit); }
            sum = sum * 10 + hit.id();
        }
        return sum;
    }

    static boolean dry(int col, int row, int width, int needed, Water water) {
        return col >= 0 && row >= 0 && col < width && ((needed & 1) == 0 || water.depth(col, row) == 0);
    }

    static void walk(int steps, int needed, Water water, List<String> out) {
        for (int i = -1; i < steps; i++) {
            if (dry(i, i * 2, 4, needed, water)) { out.add("dry " + i); }
        }
    }

    static boolean wet(int col, int row, int width, int needed, Water water) {
        return col >= 0 && col < width && ((needed & 1) == 0 || water.depth(col, row) == 0);
    }

    public static void main(String[] args) {
        List<Unit> units = new ArrayList<>(List.of(new Unit(3, 0), new Unit(1, 1), new Unit(2, 0)));
        System.out.println(once(units, true, 1, 5) + " " + once(units, false, 2, 2));
        List<String> out = new ArrayList<>();
        walk(6, 0, null, out);
        System.out.println(out);
        System.out.println(wet(1, 1, 2, 0, null) + " " + wet(1, 0, 2, 2, null) + " " + wet(4, 0, 2, 2, null));
        Water pond = null;
        System.out.println(wet(1, 1, 3, 4, pond));
    }
}

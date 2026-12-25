import java.util.*;
public class LoopsBeside {
    record Mark(int key, int time) {}
    static final class Unit {
        final int id; final World world; List<Mark> marks; int[][] queue; Unit other;
        Unit(int id, World world) { this.id = id; this.world = world; }
        void copyTo(Unit copy) {
            copy.other = this;
            if (marks != null) {
                copy.marks = new ArrayList<>();
                for (Mark m : marks) copy.marks.add(new Mark(m.key, m.time + world.now));
            }
        }
        void raise(Unit target, int by) {
            if (queue == null) queue = new int[][] {{1, 5}, {2, 6}, {3, 7}};
            for (int[] entry : queue) {
                if (entry[0] == target.id) entry[1] = Math.max(entry[1], by + target.id);
            }
        }
        boolean lists(int key) { world.asked++; if (marks == null) return false; for (Mark m : marks) if (m.key == key) return true; return false; }
        int total() { int n = 0; if (queue != null) for (int[] e : queue) n += e[0] * e[1]; return n; }
    }
    static final class World {
        int now, asked; final List<Unit> units = new ArrayList<>(); final List<Unit> live = new ArrayList<>();
        Unit add() { Unit u = new Unit(units.size() + 1, this); units.add(u); live.add(u); return u; }
        boolean any(int key) { return live.stream().anyMatch(u -> u.lists(key)); }
        void clean() { live.removeIf(u -> u.id < now && (u.other == null || u.other.id < now)); }
    }
    public static void main(String[] args) {
        World w = new World();
        for (int i = 0; i < 4; i++) w.add();
        w.units.get(0).marks = new ArrayList<>(List.of(new Mark(1, 2), new Mark(4, 9)));
        for (int i = 1; i < 4; i++) { w.now++; w.units.get(i - 1).copyTo(w.units.get(i)); w.units.get(i).raise(w.units.get(i - 1), 6 + args.length); }
        for (Unit u : w.units) {
            StringBuilder sb = new StringBuilder("u" + u.id);
            for (Mark m : u.marks) sb.append(' ').append(m.key()).append('@').append(m.time());
            System.out.println(sb + " " + u.total() + " " + u.lists(4) + " " + (u.other == null ? 0 : u.other.id));
        }
        w.clean();
        System.out.println(w.live.size() + " " + w.any(4) + " " + w.any(5) + " " + w.asked);
    }
}

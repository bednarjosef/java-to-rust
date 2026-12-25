import java.util.*;
import java.util.function.*;
public class OrderKept {
    static final class Unit {
        final int id; int x, speed; Unit rival; IntSupplier reach;
        Unit(int id, int x) { this.id = id; this.x = x; speed = id * 2; x += 1; this.x += speed; reach = () -> this.x + speed; }
        void step(World w) { x += speed; if (rival != null && rival.x < x) rival.speed++; w.moved++; }
    }
    static final class World {
        final Comparator<Unit> byX = Comparator.comparingInt((Unit u) -> u.x).thenComparing((a, b) -> b.id - a.id);
        static final Comparator<Unit> BY_ID = Comparator.comparingInt(u -> u.id);
        final List<Unit> units = new ArrayList<>(); int moved;
        Comparator<Unit> order(boolean id) { return id ? BY_ID : byX; }
        Unit first(boolean id) { Unit best = null; Comparator<Unit> o = order(id); for (Unit u : units) if (best == null || o.compare(u, best) < 0) best = u; return best; }
    }
    public static void main(String[] args) {
        World w = new World();
        for (int i = 0; i < 5; i++) { w.units.add(new Unit(i, 20 - 3 * i)); if (i > 0) w.units.get(i).rival = w.units.get(i - 1); }
        for (int n = 0; n < 4; n++) {
            for (Unit u : w.units) u.step(w);
            System.out.println(w.first(true).id + " " + w.first(false).id + " " + w.first(args.length > n).reach.getAsInt() + " " + w.moved);
        }
        w.units.sort(w.order(args.length > 0));
        for (Unit u : w.units) System.out.println(u.id + " " + u.x + " " + u.speed);
    }
}

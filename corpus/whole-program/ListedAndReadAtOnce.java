import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class ListedAndReadAtOnce {
    static class Unit {
        final int id;
        final String name;
        int health;
        Unit(int id, String name, int health) { this.id = id; this.name = name; this.health = health; }
    }

    static class Mover extends Unit {
        int speed;
        Mover(int id, String name, int health, int speed) { super(id, name, health); this.speed = speed; }
    }

    static class Shot {
        final Unit target;
        final int x;
        Shot(Unit target, int x) { this.target = target; this.x = x; }
        String told() { return target == null ? "at " + x : "at " + target.name; }
    }

    static class Yard {
        final Map<Integer, Unit> byPlace = new HashMap<>();
        final List<Shot> shots = new ArrayList<>();
        final List<Integer> reached = new ArrayList<>();
        boolean once;

        Unit unitAt(int place) { return byPlace.get(place); }

        List<Unit> between(int from, int to) {
            List<Unit> out = new ArrayList<>();
            for (int place : new int[] {1, 3, 4, 8}) {
                if (place >= from && place < to) out.add(unitAt(place));
            }
            return out;
        }

        void shoot(Unit target, int x) { shots.add(new Shot(target, x)); }

        int hit(int from, int to, int damage) {
            int hits = 0;
            for (Unit unit : between(from, to)) {
                Mover mover = unit instanceof Mover m && m.speed > 0 ? m : null;
                if (once && reached.contains(unit.id)) {
                    if (mover == null) continue;
                } else {
                    reached.add(unit.id);
                }
                if (mover != null) mover.speed--;
                unit.health -= damage;
                hits++;
                shoot(unit, from);
            }
            return hits;
        }
    }

    public static void main(String[] args) {
        Yard yard = new Yard();
        yard.byPlace.put(1, new Unit(1, "tower", 20));
        yard.byPlace.put(3, new Mover(2, "knight", 12, 1));
        yard.byPlace.put(4, new Mover(3, "archer", 5, 0));
        yard.byPlace.put(8, new Unit(4, "wall", 50));
        System.out.println(yard.hit(0, 4, 3));
        yard.once = true;
        System.out.println(yard.hit(1, 9, 2));
        yard.shoot(null, 7);
        for (Shot shot : yard.shots) System.out.println(shot.told());
        for (int place = 0; place < 9; place++) {
            Unit unit = yard.unitAt(place);
            if (unit != null) System.out.println(unit.name + " " + unit.health);
        }
    }
}

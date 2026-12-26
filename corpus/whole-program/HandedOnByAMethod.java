import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Objects that are looked up, and asked for something that keeps them: they have to be there for that. */
public class HandedOnByAMethod {
    interface Subject {
        boolean fits(int least);

        String label();
    }

    static final class Unit {
        final int id;
        final String name;
        int health;

        Unit(int id, String name, int health) {
            this.id = id;
            this.name = name;
            this.health = health;
        }

        Subject subject() {
            return new UnitSubject(this);
        }
    }

    static final class UnitSubject implements Subject {
        private final Unit unit;

        UnitSubject(Unit unit) {
            this.unit = unit;
        }

        @Override
        public boolean fits(int least) {
            return unit.health >= least && unit.id != 3;
        }

        @Override
        public String label() {
            return unit.name + "#" + unit.id + ":" + unit.health;
        }
    }

    static final class World {
        private final Map<Integer, Unit> known = new HashMap<>();
        private final List<Integer> order = new ArrayList<>();

        void add(Unit unit) {
            known.put(unit.id, unit);
            order.add(unit.id);
        }

        Unit unitOf(int id) {
            return known.get(id);
        }

        List<String> matching(int least) {
            List<String> out = new ArrayList<>();
            for (int id : order) {
                Subject subject = unitOf(id).subject();
                if (subject.fits(least)) {
                    out.add(subject.label());
                }
            }
            return out;
        }

        void hurt(int id, int by) {
            Unit unit = unitOf(id);
            if (unit != null) {
                unit.health -= by;
            }
        }
    }

    public static void main(String[] args) {
        World world = new World();
        world.add(new Unit(1, "knight", 20));
        world.add(new Unit(2, "archer", 8));
        world.add(new Unit(3, "giant", 90));
        System.out.println(world.matching(5));
        world.hurt(1, 16);
        world.hurt(9, 1);
        System.out.println(world.matching(5));
        System.out.println(world.matching(1));
    }
}

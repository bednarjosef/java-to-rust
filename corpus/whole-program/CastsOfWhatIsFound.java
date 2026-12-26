import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** A table of things of several kinds, whose users know which kind stands under each number. */
public class CastsOfWhatIsFound {
    interface Thing {
        int id();
    }

    static final class Tower implements Thing {
        final int id;
        int health;

        Tower(int id, int health) {
            this.id = id;
            this.health = health;
        }

        @Override
        public int id() {
            return id;
        }
    }

    static final class Archer implements Thing {
        final int id;
        final int target;
        int arrows;

        Archer(int id, int target, int arrows) {
            this.id = id;
            this.target = target;
            this.arrows = arrows;
        }

        @Override
        public int id() {
            return id;
        }
    }

    static final class Field {
        final Map<Integer, Thing> things = new HashMap<>();
        final List<Integer> archers = new ArrayList<>();

        void add(Thing thing) {
            things.put(thing.id(), thing);
            if (thing instanceof Archer) {
                archers.add(thing.id());
            }
        }

        Tower tower(int id) {
            Object found = things.get(id);
            return (Tower) found;
        }

        void turn() {
            for (int id : archers) {
                Thing thing = things.get(id);
                Archer archer = (Archer) thing;
                if (archer.arrows == 0) {
                    continue;
                }
                archer.arrows--;
                Tower tower = tower(archer.target);
                if (tower == null) {
                    System.out.println("nothing to aim at for " + archer.id);
                    continue;
                }
                tower.health -= 7;
                if (tower.health <= 0) {
                    System.out.println("tower " + tower.id + " falls");
                    things.remove(tower.id);
                }
            }
        }
    }

    public static void main(String[] args) {
        Field field = new Field();
        field.add(new Tower(1, 30));
        field.add(new Tower(2, 12));
        field.add(new Archer(10, 1, 4));
        field.add(new Archer(11, 2, 3));
        field.add(new Archer(12, 1, 2));
        for (int i = 0; i < 5; i++) {
            field.turn();
        }
        System.out.println(field.things.size() + " " + ((Archer) field.things.get(10)).arrows);
    }
}

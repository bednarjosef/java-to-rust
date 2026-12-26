import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Kinds of actions that share some of their fields, but not all kinds have them. The actions are
 * known in several places and change the world that they are in.
 */
public class ActionsOfKinds {
    static class Row {
        final String name;
        final int delay;

        Row(String name, int delay) {
            this.name = name;
            this.delay = delay;
        }
    }

    interface Action {
        String label();

        boolean tick(Battle battle);

        default void copied(Battle battle) {
            battle.log.add("copy of " + label());
        }
    }

    abstract static class Timed implements Action {
        protected final Row row;
        protected final int left;

        Timed(Row row) {
            this.row = row;
            this.left = row.delay;
        }

        public String label() {
            return row.name + "@" + left;
        }

        public boolean tick(Battle battle) {
            battle.health--;
            if (battle.health % 5 != 0) {
                return true;
            }
            fire(battle);
            return false;
        }

        abstract void fire(Battle battle);
    }

    static class Hit extends Timed {
        final int damage;

        Hit(Row row, int damage) {
            super(row);
            this.damage = damage;
        }

        void fire(Battle battle) {
            battle.health -= damage;
            battle.log.add(row.name + " hits for " + damage);
        }

        @Override
        public void copied(Battle battle) {
            battle.health += 2 + row.delay;
        }
    }

    static class Heal extends Timed {
        final List<Integer> steps = new ArrayList<>();

        Heal(Row row, int... all) {
            super(row);
            for (int step : all) {
                steps.add(step);
            }
        }

        void fire(Battle battle) {
            for (int step : steps) {
                battle.health += step;
            }
            battle.log.add(row.name + " heals " + steps.size() + " times");
            steps.add(row.delay);
        }
    }

    static class Follow extends Timed {
        final Action next;

        Follow(Row row, Action next) {
            super(row);
            this.next = next;
        }

        void fire(Battle battle) {
            next.copied(battle);
            battle.add(next);
        }
    }

    static class Wait implements Action {
        final int turns;

        Wait(int turns) {
            this.turns = turns;
        }

        public String label() {
            return "wait " + turns;
        }

        public boolean tick(Battle battle) {
            battle.health--;
            return battle.health % 7 != 0;
        }
    }

    static class Battle {
        final List<Action> running = new ArrayList<>();
        final Map<String, Action> known = new HashMap<>();
        final List<String> log = new ArrayList<>();
        int health = 100;

        void add(Action action) {
            running.add(action);
            known.put(action.label(), action);
        }

        void tick() {
            List<Action> now = new ArrayList<>(running);
            for (Action action : now) {
                if (!action.tick(this)) {
                    running.remove(action);
                }
            }
        }
    }

    public static void main(String[] args) {
        Battle battle = new Battle();
        Row arrow = new Row("arrow", 2);
        Row fire = new Row("fire", 3);
        Action hit = new Hit(arrow, 7);
        battle.add(hit);
        battle.add(new Wait(4));
        battle.add(new Heal(fire, 1, 2, 3));
        battle.add(new Follow(arrow, new Hit(fire, 30)));
        battle.add(new Follow(fire, new Wait(2)));
        for (int turn = 0; turn < 9 && !battle.running.isEmpty(); turn++) {
            battle.tick();
            StringBuilder line = new StringBuilder(turn + ": " + battle.health);
            for (Action action : battle.running) {
                line.append(' ').append(action.label());
            }
            System.out.println(line);
        }
        battle.log.forEach(System.out::println);
        System.out.println(battle.known.get("arrow@2") == hit);
        System.out.println(battle.known.size() + " " + hit.label());
    }
}

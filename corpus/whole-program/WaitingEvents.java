import java.util.ArrayList;
import java.util.List;

/// Things that happen to the units of a field. They wait in one list, more of them come while it is
/// worked through, and what each one is has to be found out.
public class WaitingEvents {
    interface Event {}

    record Hit(Unit on, int damage, Unit from) implements Event {}

    record Heal(Unit on, int amount) implements Event {}

    record Push(Unit on, int dx, int dy) implements Event {}

    record Burst(int x, int y, int damage) implements Event {}

    record Note(String text, List<Integer> times) implements Event {}

    record Fall(Unit unit) implements Event {}

    static class Unit {
        final String name;
        int x;
        int y;
        int health;
        int hits;
        Unit last;

        Unit(String name, int x, int y, int health) {
            this.name = name;
            this.x = x;
            this.y = y;
            this.health = health;
        }

        boolean near(int x, int y) {
            return Math.abs(this.x - x) + Math.abs(this.y - y) < 6;
        }
    }

    static class Field {
        final List<Unit> units = new ArrayList<>();
        final List<Event> waiting = new ArrayList<>();
        final List<String> log = new ArrayList<>();
        final List<Note> told = new ArrayList<>();
        Burst last;
        int fallen;

        Unit add(String name, int x, int y, int health) {
            Unit unit = new Unit(name, x, y, health);
            units.add(unit);
            return unit;
        }

        void hurt(Unit unit, int damage, Unit from) {
            boolean stood = unit.health > 0;
            unit.health -= damage;
            unit.hits++;
            if (from != null) {
                unit.last = from;
            }
            if (stood && unit.health <= 0) {
                waiting.add(new Fall(unit));
            }
        }

        void tell(Note note, int index) {
            told.add(note);
            for (int time : note.times()) {
                log.add(time + ": " + note.text() + " at " + index);
            }
        }

        void burst(Burst burst) {
            last = burst;
            for (Unit unit : units) {
                if (unit.near(burst.x(), burst.y())) {
                    hurt(unit, burst.damage(), null);
                }
            }
        }

        void work() {
            int index = 0;
            while (index < waiting.size()) {
                Event event = waiting.get(index);
                if (event instanceof Hit hit) {
                    hurt(hit.on(), hit.damage(), hit.from());
                    if (hit.damage() > 6) {
                        waiting.add(new Push(hit.on(), hit.damage() / 3, -1));
                    }
                } else if (event instanceof Heal heal) {
                    if (heal.on().health > 0) {
                        heal.on().health = Math.min(heal.on().health + heal.amount(), 30);
                    }
                } else if (event instanceof Push push) {
                    push.on().x += push.dx();
                    push.on().y += push.dy();
                } else if (event instanceof Burst burst) {
                    burst(burst);
                } else if (event instanceof Note note) {
                    tell(note, index);
                } else if (event instanceof Fall fall) {
                    fallen++;
                    Unit last = fall.unit().last;
                    String by = last == null ? "nobody" : last.name;
                    waiting.add(new Note(fall.unit().name + " falls by " + by, List.of(index, fallen)));
                    waiting.add(new Burst(fall.unit().x, fall.unit().y, 4));
                }
                index++;
            }
            waiting.clear();
        }
    }

    public static void main(String[] args) {
        Field field = new Field();
        Unit red = field.add("red", 0, 0, 20);
        Unit blue = field.add("blue", 3, 1, 12);
        Unit green = field.add("green", 9, 2, 7);
        for (int round = 0; round < 4; round++) {
            field.waiting.add(new Hit(blue, 4 + round, red));
            field.waiting.add(new Heal(red, 3 * round));
            field.waiting.add(new Hit(red, 5, green));
            field.waiting.add(new Burst(6, 1, round));
            field.waiting.add(new Note("round", List.of(round, round * 10)));
            field.work();
            for (Unit unit : field.units) {
                System.out.println(unit.name + " " + unit.x + " " + unit.y + " " + unit.health + " " + unit.hits);
            }
        }
        for (String line : field.log) {
            System.out.println(line);
        }
        for (Note note : field.told) {
            System.out.print(note.text().length() + note.times().size() + " ");
        }
        System.out.println();
        System.out.println(field.fallen + " fell, the last burst was at " + field.last.x());
    }
}

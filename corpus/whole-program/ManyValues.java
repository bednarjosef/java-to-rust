import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Objects of many values, which their constructors take in a long row. */
public class ManyValues {
    record UnitData(
            String name,
            int hitPoints,
            int damage,
            int range,
            int speed,
            int loadTime,
            int hitTime,
            int sight,
            boolean flies,
            boolean targetsGround,
            int cost,
            List<String> tags) {
        UnitData {
            tags = tags == null ? List.of() : List.copyOf(tags);
        }

        int perSecond() {
            return hitTime == 0 ? 0 : damage * 1000 / hitTime;
        }
    }

    static final class Unit {
        final UnitData data;
        final int side;
        int x;
        int y;
        int hitPoints;
        int wait;
        int stunned;
        int slowed;
        int hits;
        int walked;
        boolean gone;
        String lastSeen;
        final List<Integer> seen = new ArrayList<>();
        final Map<String, Integer> counts = new HashMap<>();

        Unit(UnitData data, int side, int x, int y) {
            this.data = data;
            this.side = side;
            this.x = x;
            this.y = y;
            this.hitPoints = data.hitPoints();
        }

        void step(Unit other) {
            if (gone || other.gone) {
                return;
            }
            int distance = Math.abs(other.x - x) + Math.abs(other.y - y);
            if (distance > data.range()) {
                x += Integer.signum(other.x - x) * data.speed();
                walked += data.speed();
                return;
            }
            if (wait > 0) {
                wait -= 1;
                return;
            }
            wait = data.loadTime();
            hits++;
            seen.add(other.hitPoints);
            counts.merge(other.data.name(), 1, Integer::sum);
            lastSeen = other.data.name();
            other.hitPoints -= data.damage();
            if (stunned == 0 && data.cost() > 4) {
                other.stunned = 2;
            }
            if (other.stunned > 0) {
                other.slowed++;
            }
            if (other.hitPoints <= 0) {
                other.gone = true;
            }
        }
    }

    static final class Table {
        final Map<String, String> cells = new HashMap<>();

        Table(String line) {
            for (String part : line.split(";")) {
                int at = part.indexOf('=');
                cells.put(part.substring(0, at), part.substring(at + 1));
            }
        }

        int number(String column) {
            String cell = cells.get(column);
            if (cell == null) {
                return 0;
            }
            return Integer.parseInt(cell);
        }

        boolean flag(String column) {
            return "yes".equals(cells.get(column));
        }

        List<String> list(String column) {
            String cell = cells.get(column);
            return cell == null ? null : List.of(cell.split(","));
        }
    }

    static UnitData read(String line) {
        Table t = new Table(line);
        return new UnitData(
                t.cells.get("name"),
                t.number("hp"),
                t.number("damage"),
                t.number("range"),
                t.number("speed"),
                t.number("load"),
                t.number("time"),
                t.number("sight"),
                t.flag("flies"),
                t.flag("ground"),
                t.number("cost"),
                t.list("tags"));
    }

    public static void main(String[] args) {
        String[] lines = {
            "name=knight;hp=60;damage=11;range=1;speed=2;load=1;time=1200;sight=5;ground=yes;cost=3;tags=melee,troop",
            "name=dragon;hp=48;damage=9;range=3;speed=3;load=2;time=1500;sight=6;flies=yes;ground=yes;cost=5",
        };
        List<UnitData> all = new ArrayList<>();
        for (String line : lines) {
            all.add(read(line));
        }
        for (UnitData d : all) {
            System.out.println(d.name() + " " + d.perSecond() + " " + d.sight() + " " + d.flies() + " "
                    + d.targetsGround() + " " + d.tags());
        }
        Unit a = new Unit(all.get(0), 0, 0, 0);
        Unit b = new Unit(all.get(1), 1, 9, 1);
        for (int i = 0; i < 40 && !a.gone && !b.gone; i++) {
            a.step(b);
            b.step(a);
        }
        for (Unit u : List.of(a, b)) {
            System.out.println(u.side + ": " + u.data.name() + " " + u.x + "," + u.y + " " + u.hitPoints + " hits "
                    + u.hits + " walked " + u.walked + " slowed " + u.slowed + " gone " + u.gone + " saw "
                    + u.lastSeen + " " + u.seen + " " + u.counts);
        }
        try {
            read("name=broken;hp=many");
        } catch (NumberFormatException e) {
            System.out.println("not a number");
        }
    }
}

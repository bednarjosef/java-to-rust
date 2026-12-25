import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** What fighters hold is given to methods that change the fighters. */
public class RowsGivenAlong {
    record Row(String name, int damage, String next, List<Integer> steps) {}

    interface Strike {
        int land(Fighter from, Fighter to);
    }

    static final class Rows {
        private final Map<String, Row> rows = new HashMap<>();

        void add(Row row) {
            rows.put(row.name(), row);
        }

        Row named(String name) {
            return name == null ? null : rows.get(name);
        }
    }

    static final class Fighter {
        final String name;
        final Arena arena;
        Row row;
        Strike strike;
        Fighter target;
        int health = 100;
        int landed;
        String last = "nothing";
        final List<Fighter> friends = new ArrayList<>();

        Fighter(String name, Arena arena, Row row) {
            this.name = name;
            this.arena = arena;
            this.row = row;
        }

        void turn() {
            if (health <= 0) {
                return;
            }
            if (target == null || target.health <= 0) {
                target = arena.nearest(this);
            }
            if (target == null) {
                return;
            }
            if (strike != null) {
                landed += strike.land(this, target);
            }
            target.hit(row, name);
            for (int step : row.steps()) {
                target.moved(step, row.name());
            }
            arena.swap(this, row.next());
        }

        void hit(Row by, String from) {
            health -= by.damage();
            last = by.name() + " of " + from;
            if (health <= 0) {
                arena.fell(this, last);
            }
            for (Fighter friend : friends) {
                friend.told(last);
            }
        }

        void moved(int step, String why) {
            health += step;
            last = last + " " + why.charAt(0) + step;
        }

        void told(String news) {
            if (health > 0 && news.length() > 14) {
                health++;
            }
        }
    }

    static final class Arena {
        final Rows rows = new Rows();
        final List<Fighter> fighters = new ArrayList<>();
        final List<String> log = new ArrayList<>();
        int rounds;

        Fighter nearest(Fighter of) {
            for (Fighter f : fighters) {
                if (f != of && f.health > 0 && !of.friends.contains(f)) {
                    return f;
                }
            }
            return null;
        }

        void swap(Fighter f, String next) {
            Row row = rows.named(next);
            if (row != null) {
                f.row = row;
            }
        }

        void fell(Fighter f, String how) {
            log.add(f.name + " fell to " + how + " in round " + rounds);
        }

        void round() {
            rounds++;
            for (Fighter f : fighters) {
                f.turn();
            }
        }
    }

    public static void main(String[] args) {
        Arena arena = new Arena();
        arena.rows.add(new Row("sword", 17, "shield", List.of(1, -2)));
        arena.rows.add(new Row("shield", 4, "sword", List.of(3)));
        arena.rows.add(new Row("bow", 11, null, List.of()));
        String[] names = {"Ann", "Bob", "Cid", "Dee"};
        String[] with = {"sword", "bow", "shield", "bow"};
        for (int i = 0; i < names.length; i++) {
            arena.fighters.add(new Fighter(names[i], arena, arena.rows.named(with[i])));
        }
        Fighter ann = arena.fighters.get(0);
        Fighter cid = arena.fighters.get(2);
        ann.friends.add(cid);
        cid.friends.add(ann);
        int bonus = args.length + 2;
        ann.strike = (from, to) -> {
            to.health -= bonus;
            return from.row.damage() + bonus;
        };
        arena.fighters.get(3).strike = (from, to) -> {
            from.health++;
            to.landed--;
            return 1;
        };
        while (arena.rounds < 12) {
            arena.round();
            StringBuilder line = new StringBuilder();
            for (Fighter f : arena.fighters) {
                line.append(f.name).append(' ').append(f.health).append('/').append(f.landed).append(' ');
            }
            System.out.println(line.toString().trim());
        }
        for (Fighter f : arena.fighters) {
            System.out.println(f.name + ": " + f.row.name() + ", " + f.last);
        }
        arena.log.forEach(System.out::println);
    }
}

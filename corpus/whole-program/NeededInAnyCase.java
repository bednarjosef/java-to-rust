import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Methods that cannot do without what they are given, although they first look at something else, stop
 * with a failure, or ask about it only in a part of the ways.
 */
public class NeededInAnyCase {
    static final class Unit {
        final String name;
        final int side;
        int points;
        Unit target;

        Unit(String name, int side, int points) {
            this.name = name;
            this.side = side;
            this.points = points;
        }
    }

    static final class Shot {
        final int damage;
        final boolean onlyEnemies;
        final int side;
        final String action;

        Shot(int damage, boolean onlyEnemies, int side, String action) {
            this.damage = damage;
            this.onlyEnemies = onlyEnemies;
            this.side = side;
            this.action = action;
        }
    }

    final Map<String, Unit> units = new HashMap<>();
    final List<String> log = new ArrayList<>();

    /** A way out comes first, but only where the unit was asked something. */
    boolean hit(Shot shot, Unit unit) {
        if (shot.action != null) {
            throw new IllegalStateException("the action " + shot.action + " is not known");
        }
        if (shot.onlyEnemies && unit.side == shot.side) {
            return false;
        }
        unit.points -= shot.damage;
        if (unit != null && unit.points <= 0) {
            log.add(unit.name + " is gone");
        }
        return unit.points <= 0;
    }

    /** Both ways need it. */
    int worth(Unit unit, boolean twice) {
        if (twice) {
            if (unit.points > 3) {
                return 2 * unit.points;
            }
        } else if (unit.side == 0) {
            return unit.points;
        }
        return unit.points - 1;
    }

    /** It can do without: what it says then is part of what it does. */
    String told(Unit unit, boolean loud) {
        if (!loud) {
            return "quiet";
        }
        return unit == null ? "nobody" : unit.name;
    }

    /** One of the ways is over before it is needed. */
    int left(Unit unit, int turns) {
        if (turns == 0) {
            return 0;
        }
        return unit.points / turns;
    }

    public static void main(String[] args) {
        NeededInAnyCase game = new NeededInAnyCase();
        game.units.put("a", new Unit("ann", 0, 5));
        game.units.put("b", new Unit("ben", 1, 9));
        game.units.get("a").target = game.units.get("b");
        Shot shot = new Shot(5, true, 0, null);
        Shot stray = new Shot(3, false, 0, null);
        System.out.println(game.hit(shot, game.units.get("a")) + " " + game.hit(shot, game.units.get("b")));
        System.out.println(game.hit(stray, game.units.get("a").target) + " " + game.hit(shot, game.units.get("a").target));
        for (String key : new String[] {"a", "b", "c"}) {
            Unit unit = game.units.get(key);
            System.out.println(game.told(unit, true) + " " + game.told(unit, false) + " " + game.left(unit, 0));
            if (unit != null) {
                System.out.println(game.worth(unit, true) + " " + game.worth(unit, false) + " " + game.left(unit, 2));
                System.out.println(game.worth(unit.target == null ? unit : unit.target, args.length > 0));
            }
        }
        game.log.forEach(System.out::println);
    }
}

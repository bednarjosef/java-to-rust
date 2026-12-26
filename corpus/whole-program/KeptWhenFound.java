import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Deque;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** What is looked up and then kept in a list: nothing asks later whether it was found, or something does. */
public class KeptWhenFound {
    static final class Unit {
        final String name;
        int health;

        Unit(String name, int health) {
            this.name = name;
            this.health = health;
        }
    }

    private final Map<Integer, Unit> units = new HashMap<>();
    private final Map<String, Unit> leaders = new TreeMap<>();
    private final Deque<Unit> waiting = new ArrayDeque<>();

    List<Unit> near(int... ids) {
        List<Unit> found = new ArrayList<>();
        for (int id : ids) {
            found.add(units.get(id));
        }
        return found;
    }

    // Some can be missing here: the list is asked.
    List<Unit> all(int count) {
        List<Unit> found = new ArrayList<>();
        for (int id = 0; id < count; id++) {
            found.add(units.get(id));
        }
        return found;
    }

    static int total(List<Unit> units) {
        int total = 0;
        for (Unit unit : units) {
            total += unit.health;
        }
        return total;
    }

    static int present(List<Unit> units) {
        int present = 0;
        for (Unit unit : units) {
            if (unit != null) {
                present++;
            }
        }
        return present;
    }

    void lead(String team, int id) {
        leaders.put(team, units.get(id));
    }

    Unit[] pair(int first, int second) {
        return new Unit[] {units.get(first), units.get(second)};
    }

    public static void main(String[] args) {
        KeptWhenFound game = new KeptWhenFound();
        String[] names = {"Knight", "Archer", "Giant", "Witch"};
        for (int i = 0; i < names.length; i++) {
            game.units.put(i, new Unit(names[i], 100 * (i + 1)));
        }
        List<Unit> near = game.near(2, 0);
        System.out.println(total(near) + " " + near.get(0).name + " " + near.size());
        near.get(1).health -= 30;
        System.out.println(total(game.near(0, 1)));
        System.out.println(present(game.all(6)) + " of 6");
        game.lead("red", 1);
        game.lead("blue", 3);
        for (Map.Entry<String, Unit> e : game.leaders.entrySet()) {
            System.out.println(e.getKey() + " " + e.getValue().name);
        }
        Unit[] pair = game.pair(3, 2);
        System.out.println(pair[0].name + " and " + pair[1].name);
        game.waiting.add(game.units.get(1));
        game.waiting.add(game.units.get(2));
        while (!game.waiting.isEmpty()) {
            System.out.println("next " + game.waiting.poll().name);
        }
        Map<String, String> words = new TreeMap<>();
        words.put("a", "first");
        List<String> shown = Arrays.asList(words.get("a"), words.get("b"));
        System.out.println(shown);
    }
}

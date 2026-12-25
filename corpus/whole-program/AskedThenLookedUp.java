import java.util.*;

/** Programs that ask whether a key is there, and then look it up. */
public class AskedThenLookedUp {
    private final Map<String, Integer> ages = new HashMap<>();
    private final Map<String, List<String>> near = new HashMap<>();
    private final Map<Integer, String> rooms = new HashMap<>();
    private final Set<String> away = new HashSet<>();
    private int changes;

    String tell(String name) {
        StringBuilder sb = new StringBuilder(name);
        if (ages.containsKey(name)) {
            int age = ages.get(name);
            sb.append(" is ").append(age);
            if (age > 30) {
                sb.append(", at least");
            }
        } else {
            sb.append(" is nobody");
        }
        return sb.toString();
    }

    int age(String name) {
        if (!ages.containsKey(name)) {
            throw new IllegalArgumentException("nobody is called " + name);
        }
        return ages.get(name);
    }

    int letters(String name) {
        int all = 0;
        if (near.containsKey(name)) {
            for (String other : near.get(name)) {
                all += other.length();
                if (near.containsKey(other)) {
                    all += near.get(other).size();
                }
            }
        }
        return all;
    }

    void link(String a, String b) {
        if (near.containsKey(a)) {
            near.get(a).add(b);
            changes++;
        } else {
            changes += 100;
            near.put(a, new ArrayList<>(List.of(b)));
        }
    }

    boolean leave(String name) {
        if (ages.containsKey(name)) {
            ages.remove(name);
            changes--;
            away.add(name);
            return true;
        }
        return false;
    }

    boolean back(String name) {
        if (away.contains(name)) {
            away.remove(name);
            ages.put(name, 1);
            return true;
        }
        return false;
    }

    void older(String name) {
        if (ages.containsKey(name)) {
            ages.put(name, ages.get(name) + 1);
        }
    }

    /** The entry changes between the two look-ups. */
    int twice(String name) {
        if (ages.containsKey(name)) {
            int before = ages.get(name);
            older(name);
            return before * 100 + ages.get(name);
        }
        return 0;
    }

    /** A room can be there, with nobody in it. */
    String room(int n) {
        if (rooms.containsKey(n)) {
            String who = rooms.get(n);
            return who == null ? "empty" : who;
        }
        return "no such room";
    }

    static long ways(Map<Integer, Long> known, int n) {
        if (n < 2) {
            return 1;
        }
        if (known.containsKey(n)) {
            return known.get(n);
        }
        long all = ways(known, n - 1) + ways(known, n - 2);
        known.put(n, all);
        return all;
    }

    public static void main(String[] args) {
        AskedThenLookedUp all = new AskedThenLookedUp();
        all.ages.put("ann", 41);
        all.ages.put("bob", 2);
        System.out.println(all.tell("ann") + "; " + all.tell("bob") + "; " + all.tell("cy") + "; " + all.age("ann"));
        all.link("ann", "bob");
        all.link("ann", "cyril");
        all.link("bob", "d");
        System.out.println(all.letters("ann") + " " + all.letters("d") + " " + all.changes);
        System.out.println(all.leave("bob") + " " + all.leave("bob") + " " + all.changes + " " + all.away);
        System.out.println(all.back("bob") + " " + all.back("bob") + " " + all.age("bob") + " " + all.twice("ann"));
        all.rooms.put(1, "ann");
        all.rooms.put(2, null);
        System.out.println(all.room(1) + ", " + all.room(2) + ", " + all.room(3));
        System.out.println(ways(new HashMap<>(), 60));
        try {
            all.age("zed");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}

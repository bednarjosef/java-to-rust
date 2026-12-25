import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Objects that are looked for, and made where there is none: from there on they are there. */
public class MadeWhereMissing {
    static class Town {
        final String name;
        final List<Town> near = new ArrayList<>();
        int visits;

        Town(String name) {
            this.name = name;
        }
    }

    private final List<Town> towns = new ArrayList<>();
    private final Map<String, Town> byName = new HashMap<>();
    private Town last;

    boolean road(String from, String to) {
        Town a = null;
        Town b = null;
        for (Town t : towns) {
            if (t.name.equals(from)) {
                a = t;
            } else if (t.name.equals(to)) {
                b = t;
            }
        }
        if (a == null) {
            a = new Town(from);
            towns.add(a);
        }
        if (b == null) {
            b = new Town(to);
            towns.add(b);
        }
        if (a.near.contains(b)) {
            return false;
        }
        a.near.add(b);
        b.near.add(a);
        return true;
    }

    Town visit(String name) {
        Town t = byName.get(name);
        if (t == null) {
            t = new Town(name);
            byName.put(name, t);
            if (name.length() > 3) {
                last = t;
            }
        }
        t.visits++;
        return t;
    }

    String next(int n) {
        String found = null;
        int at = 0;
        while (found == null) {
            if (at * at > n) {
                found = "n" + at;
            }
            at++;
        }
        List<String> all = new ArrayList<>();
        all.add(found);
        String other = null;
        if (n > 5) {
            other = "big";
        } else {
            other = "small";
        }
        all.add(other);
        return String.join(" ", all);
    }

    public static void main(String[] args) {
        MadeWhereMissing map = new MadeWhereMissing();
        System.out.println(map.road("Bern", "Ulm") + " " + map.road("Ulm", "Rom") + " " + map.road("Rom", "Ulm"));
        for (Town t : map.towns) {
            StringBuilder line = new StringBuilder(t.name).append(":");
            for (Town n : t.near) {
                line.append(' ').append(n.name);
            }
            System.out.println(line);
        }
        for (String name : "Ulm Bern Ulm Rom Bern Ulm".split(" ")) {
            System.out.print(map.visit(name).visits + " ");
        }
        System.out.println(map.last.name + " " + map.next(10) + " " + map.next(3));
    }
}

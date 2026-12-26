import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Methods that are certain to fail without one of their values, however late, and some that are not. */
public class CertainToFailWithout {
    static final class Missing extends RuntimeException {
        Missing(String message) {
            super(message);
        }
    }

    static final class Node {
        final String name;
        final int weight;
        Node next;

        Node(String name, int weight) {
            this.name = name;
            this.weight = weight;
        }
    }

    private final Map<String, Node> nodes = new HashMap<>();
    private final List<String> log = new ArrayList<>();
    private boolean quiet;

    Node find(String name) {
        return nodes.get(name);
    }

    void add(String name, int weight, String after) {
        Node node = new Node(name, weight);
        nodes.put(name, node);
        if (after != null) {
            link(find(after), node, 1);
        }
    }

    // Says so itself, before anything else.
    void link(Node from, Node to, int count) {
        if (from == null) {
            throw new IllegalArgumentException("nothing to link " + to.name + " to");
        }
        log.add("link " + count);
        from.next = to;
    }

    // Reads through it at the end of every way.
    int reach(Node node, int far) {
        System.out.println("reach " + far);
        int all = 0;
        for (int i = 0; i < far; i++) {
            all += i;
        }
        if (all > 5) {
            return all * node.weight;
        }
        return node.weight;
    }

    // Only one of the cases does without it.
    String shown(Node node, String kind) {
        switch (kind) {
            case "name":
                return node.name;
            case "weight":
                return node.name + "=" + node.weight;
            default:
                return "unknown " + kind;
        }
    }

    // Leaves before it needs the node.
    void trace(Node node) {
        if (quiet) {
            return;
        }
        log.add("at " + node.name);
    }

    // Ends the program in some cases before it needs the node, and nothing catches that.
    int hit(Node node, int damage, String weapon) {
        if (weapon == null) {
            throw new Missing("no weapon");
        }
        if (damage < 0) {
            throw new IllegalArgumentException(weapon + " heals");
        }
        if (damage > 3 && node.weight < 2) {
            return 0;
        }
        return node.weight * damage;
    }

    // Without a name there is no node.
    int cost(String name, int times) {
        Node node = find(name);
        log.add("cost of " + times);
        return node.weight * times;
    }

    int costChecked(String name) {
        Node node = nodes.get(name);
        if (node == null) {
            throw new IllegalStateException("there is no " + name);
        }
        return node.weight;
    }

    static String pick(boolean second) {
        return second ? "Bat" : null;
    }

    static String named(String name) {
        return name == null ? "nobody" : name;
    }

    // The failure is caught: it can be called without one.
    int weightOf(Node node) {
        if (node == null) {
            throw new Missing("no node");
        }
        return node.weight;
    }

    // Is shown as missing first.
    int described(String kind, Node node) {
        System.out.println(kind + " is " + (node == null ? "missing" : "there"));
        System.out.println(kind + " as " + word(node));
        return node.weight;
    }

    static String word(Node node) {
        return node + "";
    }

    int total(String first) {
        Node node = find(first);
        System.out.println("from " + first);
        int sum = node.weight;
        while (node.next != null) {
            node = node.next;
            sum += node.weight;
        }
        return sum;
    }

    public static void main(String[] args) {
        CertainToFailWithout all = new CertainToFailWithout();
        all.add("Giant", 5, null);
        all.add("Bat", 1, "Giant");
        all.add("Knight", 3, "Bat");
        System.out.println(all.reach(all.find("Bat"), 3) + " " + all.reach(all.find("Knight"), 5));
        System.out.println(all.shown(all.find("Bat"), "name") + " " + all.shown(all.find("Giant"), "weight")
            + " " + all.shown(all.find("Witch"), "age"));
        all.trace(all.find("Knight"));
        all.quiet = true;
        all.trace(all.find("Witch"));
        for (String name : List.of("Giant", "Witch")) {
            try {
                System.out.println(name + " weighs " + all.weightOf(all.find(name)));
            } catch (Missing e) {
                System.out.println(name + ": " + e.getMessage());
            }
        }
        System.out.println(all.hit(all.find("Bat"), 4, "axe") + " " + all.hit(all.find("Knight"), 4, "bow") + " "
            + all.hit(all.find("Bat"), 2, "axe"));
        System.out.println(all.cost(pick(true), 3) + " " + all.costChecked(pick(true)) + " " + named(pick(false)));
        Node none = all.find("Witch");
        System.out.println("found " + none);
        try {
            System.out.println(all.described("the witch", none));
        } catch (NullPointerException e) {
            System.out.println("no weight");
        }
        System.out.println(all.total("Giant") + " " + all.total("Bat"));
        System.out.println(all.log);
    }
}

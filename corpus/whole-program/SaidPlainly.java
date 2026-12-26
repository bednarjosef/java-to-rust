import java.util.ArrayList;
import java.util.List;
import java.util.Set;

/** What Java says in many words, and what is left over once a program is flat. */
public class SaidPlainly {
    enum Kind { KNIGHT, ARCHER, TOWER, HUT, SPELL }

    static final int MOST = 9;

    static int cost(Kind kind) {
        switch (kind) {
            case KNIGHT: return 3;
            case ARCHER: return 3;
            case TOWER: return 0;
            case HUT: return 5;
            case SPELL: return 0;
            default: throw new IllegalStateException("no cost");
        }
    }

    static int least(int size) {
        return size < 1 ? size : 1;
    }

    static int within(int level) {
        return Math.max(Math.min(level, MOST), 1);
    }

    static boolean reads(List<String> columns) {
        return columns.stream().allMatch(it -> Set.of("Damage", "Radius", "Flags").contains(it));
    }

    static boolean only(List<String> flags) {
        return flags.stream().allMatch(Set.of("Hidden")::contains);
    }

    static String side(int x, int half, boolean turned) {
        String side = "left";
        if (x > half) {
            side = "right";
        }
        int step = 1;
        if (turned) {
            step = -1;
        } else if (x == half) {
            step = 0;
        }
        return side + step;
    }

    static int dealt(int[] hits) {
        List<Integer> all = new ArrayList<>();
        int sum = 0;
        for (int hit : hits) {
            all.add(hit);
            sum += hit;
        }
        return sum;
    }

    static int reach(int level, int radius) {
        int reach = Math.max(level, 3);
        reach += radius;
        if (reach > 5) {
            reach = level * 2;
            reach -= radius - 1;
        }
        return reach * reach;
    }

    static String first(List<String> all, String start) {
        for (String one : all) {
            if (one.startsWith(start)) {
                return one;
            }
        }
        return null;
    }

    static String best(List<String> all, String start) {
        String found = first(all, start);
        if (found == null) {
            found = first(all, start.substring(0, 1));
        }
        return found;
    }

    static List<String> names(String all, boolean more) {
        List<String> out = new ArrayList<>();
        out.add("first");
        if (more) {
            for (String name : all.split(",")) {
                out.add(name.trim());
            }
        }
        return out;
    }

    static boolean open(boolean shaped, int radius) {
        return shaped && (!shaped || radius > 2) || radius == 77 || radius == 77;
    }

    static int half(int size) {
        if (size < 0) {
            throw new IllegalArgumentException("no size: " + size);
        }
        if (size > 100 || size == 50) {
            throw new IllegalArgumentException(size + " is too much");
        }
        return size / 2;
    }

    public static void main(String[] args) {
        for (Kind kind : Kind.values()) {
            System.out.println(kind + " " + cost(kind));
        }
        System.out.println(least(-4) + " " + least(0) + " " + least(7));
        System.out.println(within(-4) + " " + within(5) + " " + within(70));
        System.out.println(reads(List.of("Radius", "Damage")) + " " + reads(List.of("Radius", "Speed")));
        System.out.println(only(List.of("Hidden")) + " " + only(List.of("Hidden", "Shown")));
        System.out.println(side(1, 4, false) + " " + side(4, 4, false) + " " + side(6, 4, true));
        System.out.println(dealt(new int[] {3, 4, 5}));
        System.out.println(reach(1, 1) + " " + reach(7, 2) + " " + reach(4, -1));
        System.out.println(best(List.of("one", "two", "three"), "th") + " " + best(List.of("one", "two"), "th"));
        System.out.println(names("a, b", true) + " " + names("a, b", false));
        System.out.println(open(true, 3) + " " + open(true, 1) + " " + open(false, 9) + " " + open(false, 77));
        System.out.println(half(20) + " " + half(100));
        System.out.println(half(args.length + 50));
    }
}

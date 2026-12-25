import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;

/** Lists and arrays are compared by what is in them, wherever they are kept and whatever can be missing. */
public class ComparedByContents {
    private final Map<String, List<String>> teams = new HashMap<>();
    private final List<List<Integer>> groups = new ArrayList<>();
    private List<Integer> current;

    void join(String team, String who) {
        List<String> members = teams.get(team);
        if (members == null) {
            members = new ArrayList<>();
            teams.put(team, members);
        }
        members.add(who);
    }

    void start(int first) {
        current = new ArrayList<>();
        current.add(first);
        groups.add(current);
    }

    void more(int next) {
        current.add(next);
    }

    static void compare(String what, Object a, Object b) {
        System.out.println(what + ": " + Objects.equals(a, b));
    }

    static double[] halves(double[] from, int n) {
        double[] out = new double[n];
        for (int i = 0; i < n && i < from.length; i++) {
            out[i] = from[i] / 2;
        }
        return out;
    }

    static double[][] rows(boolean known) {
        double[][] rows = new double[2][];
        if (known) {
            rows[0] = new double[] {1, 2, 3};
        }
        return rows;
    }

    public static void main(String[] args) {
        ComparedByContents c = new ComparedByContents();
        c.join("red", "Ada");
        c.join("red", "Bob");
        c.join("blue", "Cy");
        Map<String, List<String>> expected = Map.of("red", List.of("Ada", "Bob"), "blue", List.of("Cy"));
        System.out.println(expected.equals(c.teams) + " " + c.teams.equals(Map.of("red", List.of("Ada"))));
        c.start(1);
        c.more(2);
        c.start(3);
        System.out.println(c.groups.equals(List.of(List.of(1, 2), List.of(3))));
        System.out.println(!List.of(List.of(1, 2), List.of(4)).equals(c.groups));
        System.out.println(c.current.equals(List.of(3)) + " " + c.groups.get(0).equals(c.current));

        double[] three = {2, 4, 6};
        System.out.println(Arrays.equals(new double[] {1, 2, 3}, halves(three, 3)));
        System.out.println(Arrays.equals(three, halves(three, 2)));
        double[][] first = {{1, 2, 3}, null};
        System.out.println(Arrays.deepEquals(first, rows(true)) + " " + Arrays.deepEquals(first, rows(false)));
        String[] names = {"x", null};
        String[] others = new String[2];
        others[0] = "x";
        System.out.println(Arrays.equals(names, others));

        compare("a text and a number", "1", 1);
        compare("a text and a list", "1", List.of("1"));
        compare("two texts", "1", String.valueOf(1));
        compare("two lists", List.of("1"), Arrays.asList("1"));
    }
}

import java.util.ArrayList;
import java.util.List;
import java.util.Set;

/** Lists and sets that are written out once and only read, and one that the program changes. */
public class ConstantLists {
    private static final List<String> NAMES = List.of("oak", "elm", "larch", "yew");
    private static final List<Integer> HEIGHTS = List.of(21, 30, 45, 20);
    private static final Set<String> EVERGREEN = Set.of("yew", "pine", "fir");
    private static final List<List<Integer>> STEPS = List.of(List.of(0, 1), List.of(1, 0), List.of(0, -1));
    private static final List<String> SEEN = new ArrayList<>(List.of("ash"));

    private static List<String> tallerThan(int height) {
        List<String> found = new ArrayList<>();
        for (int i = 0; i < NAMES.size(); i++) {
            if (HEIGHTS.get(i) > height) {
                found.add(NAMES.get(i));
            }
        }
        return found;
    }

    private static String kind(String name) {
        return EVERGREEN.contains(name) ? "evergreen" : "deciduous";
    }

    private static int longest(List<String> names) {
        return names.stream().mapToInt(String::length).max().orElse(0);
    }

    public static void main(String[] args) {
        System.out.println(tallerThan(20) + " " + tallerThan(40));
        for (String name : NAMES) {
            System.out.println(name + " is " + kind(name) + ", at " + NAMES.indexOf(name));
        }
        System.out.println(longest(NAMES) + " " + longest(tallerThan(29)) + " " + NAMES.contains("fir"));

        int x = 0;
        int y = 0;
        for (List<Integer> step : STEPS) {
            x += step.get(0);
            y += step.get(1);
        }
        System.out.println(x + " " + y);

        SEEN.add(NAMES.get(1));
        List<String> all = new ArrayList<>(NAMES);
        all.removeAll(SEEN);
        System.out.println(SEEN + " " + all + " " + String.join("-", NAMES));
    }
}

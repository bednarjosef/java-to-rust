import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.stream.Collectors;

public class IteratorsBeside {
    record Place(int line, String file) {}

    static List<Place> places(int n) {
        List<Place> out = new ArrayList<>();
        for (int i = 0; i < n; i++) {
            out.add(new Place(i * 3, "f" + i));
        }
        return out;
    }

    static String at(Place p, String what) {
        return p.file() + ":" + p.line() + " " + what;
    }

    static List<String> placed(List<String> what) {
        Iterator<Place> it = places(what.size()).iterator();
        return what.stream().map(w -> at(it.next(), w)).collect(Collectors.toList());
    }

    static boolean same(List<String> a, Collection<String> b) {
        Iterator<String> other = b.iterator();
        for (String s : a) {
            if (!other.hasNext() || !other.next().equals(s)) {
                return false;
            }
        }
        return !other.hasNext();
    }

    static String paired(Set<String> names, Map<String, Integer> sizes) {
        StringBuilder out = new StringBuilder();
        Iterator<String> name = names.iterator();
        Iterator<Integer> size = sizes.values().iterator();
        while (name.hasNext() && size.hasNext()) {
            String n = name.next();
            int s = size.next();
            out.append(n).append('=').append(s).append(' ');
        }
        if (name.hasNext()) {
            out.append("more names");
        }
        return out.toString();
    }

    static int widest(Map<String, Integer> sizes) {
        Iterator<Map.Entry<String, Integer>> all = sizes.entrySet().iterator();
        Map.Entry<String, Integer> best = all.next();
        while (all.hasNext()) {
            Map.Entry<String, Integer> e = all.next();
            if (e.getValue() > best.getValue()) {
                best = e;
            }
        }
        return best.getValue() + best.getKey().length();
    }

    public static void main(String[] args) {
        System.out.println(placed(List.of("a", "b", "c")));
        Set<String> names = new LinkedHashSet<>(Arrays.asList("x", "y", "z"));
        System.out.println(same(Arrays.asList("x", "y", "z"), names) + " " + same(Arrays.asList("x", "y"), names));
        System.out.println(same(List.of("x", "y"), new ArrayList<>(List.of("x"))));
        Map<String, Integer> sizes = new LinkedHashMap<>();
        sizes.put("one", 1);
        sizes.put("eleven", 11);
        System.out.println(paired(names, sizes));
        System.out.println(widest(sizes));
    }
}

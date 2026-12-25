import java.util.*;
/** All elements of a list go to the end of another one, or to a place in it. */
public class AddedLists {
    static List<Integer> sort(List<Integer> v) {
        if (v.size() < 2) return v;
        int p = v.get(0);
        List<Integer> less = new ArrayList<>(), more = new ArrayList<>();
        for (int i = 1; i < v.size(); i++) if (v.get(i) < p) less.add(v.get(i)); else more.add(v.get(i));
        List<Integer> out = new ArrayList<>();
        out.addAll(sort(less));
        out.add(p);
        out.addAll(sort(more));
        return out;
    }
    static List<String> join(List<String> a, List<String> b) {
        List<String> out = new ArrayList<>(a);
        out.addAll(b);
        out.addAll(a);
        List<String> more = new ArrayList<>();
        for (String s : a) more.add(s + "!");
        out.addAll(more);
        List<String> kept = new ArrayList<>();
        for (String s : b) kept.add(s + "?");
        out.addAll(kept);
        System.out.println(kept.size());
        Set<String> set = new TreeSet<>();
        set.addAll(kept); set.addAll(more);
        System.out.println(set);
        return out;
    }
    final List<int[]> all = new ArrayList<>();
    void add(List<int[]> more) { all.addAll(more); all.addAll(0, more); }
    public static void main(String[] args) {
        System.out.println(sort(List.of(3, 1, 2, 5, 4)));
        System.out.println(join(List.of("a", "b"), List.of("c")));
        List<String> t = new ArrayList<>(Arrays.asList("a", "b"));
        t.addAll(1, List.of("x", "y"));
        t.addAll(t.size(), t);
        t.addAll(0, new TreeSet<>(t));
        System.out.println(t + " " + t.addAll(2, List.of("in")));
        try {
            t.addAll(99, List.of("far"));
        } catch (IndexOutOfBoundsException e) {
            System.out.println("no such place");
        }
        AddedLists a = new AddedLists(); a.add(List.of(new int[] {1, 2})); System.out.println(a.all.size() + " " + a.all.get(1)[1]);
    }
}

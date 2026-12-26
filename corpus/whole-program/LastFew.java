import java.util.*;

/** A table that forgets what was used least, and one that is asked for its ends. */
public class LastFew {
    static class Recent<K, V> extends LinkedHashMap<K, V> {
        private static final long serialVersionUID = 1L;
        private final int most;
        Recent(int most) { super(16, 0.75f, true); this.most = most; }
        @Override protected boolean removeEldestEntry(Map.Entry<K, V> eldest) { return size() > most; }
    }
    public static void main(String[] args) {
        Recent<String, Integer> recent = new Recent<>(2);
        recent.put("a", 1);
        recent.put("b", 2);
        System.out.println(recent.get("a"));
        recent.put("c", 3);
        System.out.println(recent + " " + recent.containsKey("b"));
        LinkedHashMap<String, Integer> all = new LinkedHashMap<>();
        System.out.println(all.firstEntry() == null);
        for (String s : "x yy zzz".split(" ")) all.put(s, s.length());
        System.out.println(all.firstEntry().getKey() + all.lastEntry().getValue());
        Map.Entry<String, Integer> first = all.pollFirstEntry();
        System.out.println(first.getKey() + " " + all.pollLastEntry().getValue() + " " + all);
    }
}

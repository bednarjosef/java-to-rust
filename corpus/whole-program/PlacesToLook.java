import java.util.*;

public class PlacesToLook {
    interface Place { Collection<String> paths(); }

    static class One implements Place {
        private String dir;
        void set(String dir) { this.dir = dir; }
        @Override public Collection<String> paths() { return dir == null ? null : Collections.singleton(dir); }
    }

    static class Many implements Place {
        private final List<String> dirs = new ArrayList<>();
        Many with(String dir) { dirs.add(dir); return this; }
        @Override public Collection<String> paths() { return dirs; }
    }

    static class Named implements Place {
        private final Map<String, String> byName = new TreeMap<>();
        Named with(String name, String dir) { byName.put(name, dir); return this; }
        @Override public Collection<String> paths() {
            if (byName.isEmpty()) return Collections.emptyList();
            return byName.keySet();
        }
        boolean has(String dir) { return contains(byName.values(), dir) || contains(byName.keySet(), dir); }
    }

    static boolean contains(Collection<String> among, String dir) {
        for (String one : among) if (dir.startsWith(one)) return true;
        return among.contains("*");
    }

    static String look(Place place) {
        Collection<String> paths = place.paths();
        if (paths == null) return "nowhere";
        StringBuilder all = new StringBuilder();
        for (String path : paths) all.append('<').append(path).append('>');
        return all.append(paths.size()).toString();
    }

    public static void main(String[] args) {
        One one = new One();
        System.out.println(look(one));
        one.set("lib");
        Named named = new Named();
        System.out.println(look(one) + " " + look(new Many().with("a").with("b")) + " " + look(named));
        named.with("src", "main").with("doc", "text");
        System.out.println(look(named) + " " + named.has("maintain") + " " + named.has("srcs") + " " + named.has("other"));
        System.out.println(one.paths().iterator().next() + " " + contains(one.paths(), "library"));
    }
}

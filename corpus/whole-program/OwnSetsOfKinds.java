import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.function.Function;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class OwnSetsOfKinds {
    abstract static class Ref {
        final int depth;

        Ref(int depth) {
            this.depth = depth;
        }

        @Override
        public boolean equals(Object o) {
            return o != null && o.getClass() == getClass() && ((Ref) o).depth == depth;
        }

        @Override
        public int hashCode() {
            return depth;
        }
    }

    static class ThisRef extends Ref {
        ThisRef(int depth) {
            super(depth);
        }

        @Override
        public String toString() {
            return "this" + depth;
        }
    }

    static class VarRef extends Ref {
        VarRef(int depth) {
            super(depth);
        }

        @Override
        public String toString() {
            return "var" + depth;
        }
    }

    static class RefSet<T extends Ref> extends HashSet<T> {
        RefSet() {
            super(8);
        }

        static <T extends Ref> RefSet<T> newEmpty() {
            return new RefSet<>();
        }

        Stream<T> at(int depth) {
            return stream().filter(r -> r.depth == depth).collect(Collectors.toList()).stream();
        }

        boolean discard(int depth) {
            return removeIf(r -> r instanceof VarRef v && v.depth == depth);
        }

        void replace(int depth, Function<? super T, ? extends T> mapper) {
            List<T> old = at(depth).collect(Collectors.toCollection(ArrayList::new));
            removeAll(old);
            old.stream().map(mapper).forEach(this::add);
        }

        @Override
        @SuppressWarnings("unchecked")
        public RefSet<T> clone() {
            return (RefSet<T>) super.clone();
        }
    }

    static class SearchPath extends LinkedHashSet<String> {
        private boolean expand = false;
        private String emptyDefault = null;

        SearchPath expand(boolean x) {
            expand = x;
            return this;
        }

        SearchPath emptyDefault(String x) {
            emptyDefault = x;
            return this;
        }

        SearchPath addAllOf(Iterable<? extends String> files) {
            if (files != null) {
                for (String file : files) {
                    addFile(file);
                }
            }
            return this;
        }

        SearchPath addText(String files) {
            if (files != null) {
                for (String part : files.split(":")) {
                    addFile(part.isEmpty() ? emptyDefault : part);
                }
            }
            return this;
        }

        void addFile(String file) {
            if (file == null || contains(file)) {
                return;
            }
            add(file);
            if (expand) {
                add(file + "/classes");
            }
        }
    }

    static class Location {
        Collection<String> searchPath;

        void setPaths(Iterable<? extends String> files) {
            SearchPath p;
            if (files == null) {
                p = new SearchPath().emptyDefault(".").addText("a::b");
            } else {
                p = new SearchPath().expand(true).addAllOf(files);
            }
            searchPath = Collections.unmodifiableCollection(p);
        }

        Collection<String> getPaths() {
            return searchPath;
        }
    }

    public static void main(String[] args) {
        RefSet<Ref> refs = RefSet.newEmpty();
        refs.add(new ThisRef(1));
        refs.add(new VarRef(1));
        refs.add(new VarRef(2));
        refs.add(new VarRef(2));
        RefSet<Ref> before = refs.clone();
        System.out.println(refs.size() + " " + refs.discard(1) + " " + refs.size());
        refs.replace(2, r -> new VarRef(3));
        for (int i = 1; i < 4; i++) {
            System.out.println(i + " " + before.at(i).count() + " " + refs.at(i).toList());
        }
        System.out.println(before.containsAll(refs) + " " + before.equals(refs) + " " + before.size());
        Location at = new Location();
        at.setPaths(null);
        System.out.println(at.getPaths());
        at.setPaths(List.of("lib", "ext", "lib"));
        for (String path : at.getPaths()) {
            System.out.println(path);
        }
        System.out.println(at.getPaths().contains("ext"));
    }
}

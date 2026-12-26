import java.util.HashSet;
import java.util.Objects;
import java.util.Set;

public class ByOwner {
    static class Type {
        final String name;

        Type(String name) {
            this.name = name;
        }
    }

    static class Ref {
        final Type type;

        Ref(Type type) {
            this.type = type;
        }

        @Override
        public int hashCode() {
            return getClass().hashCode() ^ type.hashCode();
        }

        @Override
        public boolean equals(Object o) {
            if (o == this) {
                return true;
            }
            if (o == null || o.getClass() != getClass()) {
                return false;
            }
            Ref that = (Ref) o;
            return type == that.type;
        }
    }

    static class Deep extends Ref {
        final int depth;

        Deep(int depth, Ref ref) {
            super(ref.type);
            this.depth = depth;
        }

        @Override
        public int hashCode() {
            return super.hashCode() ^ Objects.hash(depth);
        }

        @Override
        public boolean equals(Object o) {
            if (o == this) {
                return true;
            }
            if (!super.equals(o)) {
                return false;
            }
            Deep that = (Deep) o;
            return depth == that.depth;
        }
    }

    static class Named extends Ref {
        final Type of;

        Named(Type of, Type type) {
            super(type);
            this.of = of;
        }

        @Override
        public int hashCode() {
            return super.hashCode() ^ Objects.hashCode(of);
        }

        @Override
        public boolean equals(Object o) {
            if (o == this) {
                return true;
            }
            if (!super.equals(o)) {
                return false;
            }
            Named that = (Named) o;
            return Objects.equals(of, that.of);
        }
    }

    public static void main(String[] args) {
        Type a = new Type("a");
        Type b = new Type("a");
        Set<Ref> refs = new HashSet<>();
        Ref first = new Ref(a);
        refs.add(first);
        refs.add(new Ref(b));
        refs.add(new Ref(a));
        refs.add(new Deep(1, first));
        refs.add(new Deep(1, first));
        refs.add(new Deep(2, first));
        refs.add(new Named(a, b));
        refs.add(new Named(b, b));
        refs.add(new Named(a, b));
        int names = 0;
        for (Ref r : refs) {
            names += r.type.name.length();
        }
        System.out.println(refs.size() + " " + names + " " + refs.contains(new Deep(2, first)) + " " + refs.contains(new Deep(3, first)));
    }
}

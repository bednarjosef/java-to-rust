public class BoundOnlyInside {
    static class Note {
        final String type;
        final int count;

        Note(String type, int count) {
            this.type = type;
            this.count = count;
        }
    }

    static class Many extends Note {
        Many(String type) {
            super(type, 2);
        }
    }

    static class Kept<T extends Note> {
        T last;
        T most;

        void put(T one) {
            last = one;
            if (most == null || one.count > most.count) {
                most = one;
            }
        }
    }

    // Nothing that the method is given says what T is.
    @SuppressWarnings("unchecked")
    static <T extends Note> void look(String[] types) {
        Kept<T> kept = new Kept<>();
        for (String type : types) {
            T one = (T) (type.startsWith("*") ? new Many(type) : new Note(type, 1));
            System.out.println(one.type + " " + one.count);
            kept.put(one);
        }
        T most = kept.most;
        System.out.println(kept.last.type + " after " + most.type + " " + largest(most, kept.last).type);
    }

    static <T extends Note> T largest(T a, T b) {
        return a.count >= b.count ? a : b;
    }

    public static void main(String[] args) {
        look(new String[] {"a", "*b", "c"});
        look(new String[] {"d", "e"});
    }
}

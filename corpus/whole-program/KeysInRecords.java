import java.util.*;

public class KeysInRecords {
    static class Name {
        final String text;
        int uses;

        Name(String text) {
            this.text = text;
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Name n && n.text.equalsIgnoreCase(text);
        }

        @Override
        public int hashCode() {
            return text.toLowerCase().hashCode();
        }
    }

    record Both(Name first, Name second) {}

    static class Desk {
        final List<Both> seen = new ArrayList<>();
        Name last;

        boolean has(Both b) {
            return seen.contains(b);
        }

        int place(Both b) {
            return seen.indexOf(b);
        }

        boolean same(Both a, Both b) {
            return a.equals(b);
        }

        void see(Both b) {
            seen.add(b);
            last = b.first();
            last.uses++;
        }
    }

    public static void main(String[] args) {
        Desk desk = new Desk();
        Name a = new Name("Ada");
        Name b = new Name("Bob");
        Name c = new Name("BOB");
        desk.see(new Both(a, b));
        desk.see(new Both(b, c));
        a.uses += 10;
        Both asked = new Both(a, c);
        System.out.println(desk.has(asked) + " " + desk.place(asked) + " " + desk.same(asked, new Both(c, a)));
        Map<Both, Integer> counts = new HashMap<>();
        counts.merge(asked, 1, Integer::sum);
        counts.merge(new Both(a, b), 1, Integer::sum);
        System.out.println(counts.size() + " " + a.uses + " " + desk.last.uses);
    }
}

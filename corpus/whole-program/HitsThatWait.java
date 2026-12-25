import java.util.ArrayList;
import java.util.List;

/** Hits of several kinds that wait in a list, beside two kinds of sources that never meet. */
public class HitsThatWait {
    sealed interface Queued permits Typed, Direct, Area, Kill, Clear {}
    static final class Unit { int hits = 10; final String name; Unit(String n) { name = n; } }
    record Typed(Unit source, Unit target, int damage, Unit area, int x) implements Queued {
        Typed(Unit source, Unit target, int damage) { this(source, target, damage, null, 0); }
    }
    record Direct(Unit target, int damage, int side) implements Queued {}
    record Area(Unit target, int damage, int radius) implements Queued {}
    record Kill(Unit target) implements Queued {}
    record Clear(Unit target, Unit source, Unit area, Integer amount, int added, int first, int second, String name)
            implements Queued {}

    /** Two classes that never meet, beside those that do. */
    interface Source { String next(); }
    static final class Words implements Source {
        int at;
        final String[] words;
        Words(String... words) { this.words = words; }
        public String next() { return at < words.length ? words[at++] : null; }
    }
    static final class Lines implements Source {
        int left = 2;
        public String next() { return left-- > 0 ? "line" + left : null; }
    }
    static final class Counter {
        final Source from;
        int n;
        Counter(Source from) { this.from = from; }
        int all() { while (from.next() != null) n++; return n; }
    }
    static String two(Source s) { return s.next() + s.next(); }

    static final List<Queued> all = new ArrayList<>();

    static void clear(Clear due) {
        Unit target = due.target();
        if (target.hits == 100) return;
        Unit source = due.source() == null || due.source().hits == 0 ? null : due.source();
        Unit area = due.area() == null || due.area().hits == 0 ? null : due.area();
        int amount = due.amount() != null ? due.amount() : due.added() * 2;
        for (int i = 0; i < due.first(); i++) {
            target.hits -= amount + due.second();
            if (source != null) source.hits++;
            if (area != null) area.hits++;
        }
        System.out.println(due.name() + " " + due.second());
    }

    static void area(Typed due) {
        Unit target = due.target();
        Unit source = due.source() == null || due.source().hits == 0 ? null : due.source();
        target.hits -= due.damage() * 2 + due.x();
        if (source != null) source.hits += 2;
    }

    static void drain() {
        for (int i = 0; i < all.size(); i++) {
            Queued queued = all.get(i);
            if (queued instanceof Direct hit) {
                hit.target().hits -= hit.damage() + hit.side();
                if (hit.side() == 1) all.add(new Kill(hit.target()));
                continue;
            }
            if (queued instanceof Area hit) {
                hit.target().hits -= hit.damage() * hit.radius();
                continue;
            }
            if (queued instanceof Kill kill) {
                kill.target().hits = 0;
                continue;
            }
            if (queued instanceof Clear kill) {
                clear(kill);
                continue;
            }
            Typed hit = (Typed) queued;
            Unit target = hit.target();
            if (target.hits == 0) {
                continue;
            }
            if (hit.area() != null) {
                area(hit);
                continue;
            }
            Unit source = hit.source() == null || hit.source().hits == 0 ? null : hit.source();
            target.hits -= hit.damage() + hit.x();
            if (source != null) source.hits++;
        }
        all.clear();
    }

    public static void main(String[] args) {
        Unit a = new Unit("a"), b = new Unit("b");
        all.add(new Direct(a, 3, 0));
        all.add(new Area(b, 2, 2));
        all.add(new Direct(b, 1, 1));
        all.add(new Clear(a, b, null, 5, 1, 2, 3, "first"));
        all.add(new Typed(a, b, 1));
        all.add(new Typed(null, b, 2, a, 1));
        all.add(new Clear(b, b, a, null, 1, 2, 3, "other"));
        drain();
        System.out.println(new Counter(new Words("x", "y")).all() + two(new Lines()));
        System.out.println(a.name + a.hits + " " + b.name + b.hits);
    }
}

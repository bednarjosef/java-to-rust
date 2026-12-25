import java.util.*;

public class BesideItsWhole {
    static final class Queries {
        final int limit; final List<Integer> steps;
        Queries(int limit, List<Integer> steps) { this.limit = limit; this.steps = steps; }
        boolean allows(int at) { return at < limit && !steps.contains(at); }
    }
    static final class Chain {
        int at; int resets; final Queries queries;
        Chain(Queries queries) { this.queries = queries; }
    }
    static void advance(Queries queries, Chain chain, int by) {
        for (int i = 0; i < by; i++) {
            if (queries.allows(chain.at + 1)) { chain.at++; } else { chain.resets++; chain.at += 2; }
        }
    }
    static void run(Chain chain, int times) {
        for (int i = 0; i < times; i++) { advance(chain.queries, chain, i); }
    }
    public static void main(String[] args) {
        Chain a = new Chain(new Queries(9, List.of(2, 5)));
        Chain b = new Chain(new Queries(4, List.of()));
        run(a, 4); run(b, 5);
        System.out.println(a.at + " " + a.resets + " " + b.at + " " + b.resets + " " + b.queries.limit);
    }
}

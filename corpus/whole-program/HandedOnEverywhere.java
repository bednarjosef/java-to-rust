import java.util.*;

/** What the program has only one of, kept by many objects and handed on by many methods. */
public class HandedOnEverywhere {
    static final class Limits {
        int slowest = 3;
        final Map<String, Integer> speeds = new HashMap<>();

        int speed(String name) {
            return Math.max(slowest, speeds.getOrDefault(name, 0));
        }
    }

    static final class Chain {
        final Limits limits;
        final List<Chain> waiting;
        final String name;
        int links;
        int covered;

        Chain(Limits limits, List<Chain> waiting, String name, int links) {
            this.limits = limits;
            this.waiting = waiting;
            this.name = name;
            this.links = links;
        }

        void step() {
            follow(limits, this);
            if (links == 0) {
                waiting.remove(this);
            }
        }

        boolean fast() {
            return Routes.isFast(limits, this);
        }
    }

    static final class Routes {
        static boolean isFast(Limits limits, Chain chain) {
            return limits.speed(chain.name) > limits.slowest;
        }

        static void slow(Limits limits, Chain chain) {
            limits.slowest++;
            chain.covered -= 1;
        }
    }

    static void follow(Limits limits, Chain chain) {
        advance(limits, chain, 1);
        if (chain.links % 3 == 0) {
            Routes.slow(limits, chain);
        }
    }

    static void advance(Limits limits, Chain chain, int by) {
        chain.covered += limits.speed(chain.name) * by;
        chain.links--;
    }

    static final class Yard {
        final Limits limits = new Limits();
        final List<Chain> waiting = new ArrayList<>();
        final List<Chain> all = new ArrayList<>();

        Yard(int links) {
            limits.speeds.put("long", 7);
            limits.speeds.put("short", 2);
            for (String name : List.of("long", "short", "other")) {
                Chain chain = new Chain(limits, waiting, name, links++);
                waiting.add(chain);
                all.add(chain);
            }
        }

        int run() {
            int steps = 0;
            while (!waiting.isEmpty()) {
                for (Chain chain : new ArrayList<>(waiting)) {
                    chain.step();
                    steps++;
                }
            }
            return steps;
        }
    }

    public static void main(String[] args) {
        Yard yard = new Yard(4 + args.length);
        System.out.println(yard.run() + " steps, slowest " + yard.limits.slowest);
        for (Chain chain : yard.all) {
            System.out.println(chain.name + " " + chain.covered + " " + chain.fast());
        }
        advance(yard.limits, yard.all.get(1), 10);
        System.out.println(yard.all.get(1).covered + " " + yard.waiting.size());
    }
}

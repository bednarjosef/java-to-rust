import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;

/** A builder that says what it is given, checks it, and hands what it holds on to what it builds. */
public class RouteBuilders {
    static final class Route {
        private final String path;
        private final List<String> stops;
        private final Map<String, Integer> fares;
        private final Set<String> names;

        Route(String path, List<String> stops, Map<String, Integer> fares, Set<String> names) {
            this.path = path;
            this.stops = stops;
            this.fares = fares;
            this.names = names;
        }

        int fare(String... of) {
            int sum = 0;
            for (String stop : of) {
                Integer fare = fares.get(stop);
                if (fare == null) {
                    throw new IllegalArgumentException("no fare for " + stop);
                }
                sum += fare;
            }
            return sum;
        }

        Route setFare(String stop, int fare) {
            if (!names.contains(stop)) {
                throw new IllegalArgumentException("no stop " + stop + " in " + new TreeSet<>(names));
            }
            fares.put(stop, fare);
            return this;
        }
    }

    static final class RouteBuilder {
        private final String path;
        private final List<String> stops;
        private final Map<String, Integer> fares;
        private final Set<String> names;
        private boolean circular;

        RouteBuilder(String path) {
            if (path == null || path.trim().length() == 0) {
                throw new IllegalArgumentException("a route needs a path");
            }
            this.path = path;
            this.stops = new ArrayList<>(4);
            this.fares = new HashMap<>(4);
            this.names = new HashSet<>(4);
        }

        RouteBuilder stop(String name) {
            stops.add(name);
            names.add(name);
            return this;
        }

        RouteBuilder stops(String... all) {
            for (String name : all) {
                stop(name);
            }
            return this;
        }

        RouteBuilder fare(String name, int fare) {
            checkFare(fare);
            fares.put(name, fare);
            return this;
        }

        RouteBuilder circular(boolean circular) {
            this.circular = circular;
            return this;
        }

        private void checkFare(int fare) {
            if (fare < 0) {
                throw new IllegalArgumentException("a fare of " + fare);
            }
        }

        Route build() {
            if (stops.isEmpty()) {
                throw new IllegalStateException("a route without stops");
            }
            for (String name : names) {
                if (!fares.containsKey(name)) {
                    fares.put(name, 1);
                }
            }
            if (circular) {
                stops.add(stops.get(0));
            }
            return new Route(path, stops, fares, names);
        }
    }

    public static void main(String[] args) {
        Route route = new RouteBuilder("/north").stops("Mill", "Bridge", "Park").fare("Park", 3).circular(true).build();
        System.out.println(route.path + " " + route.stops + " " + route.fare("Mill", "Park"));
        System.out.println(route.setFare("Mill", 5).setFare("Bridge", 2).fare("Mill", "Bridge", "Park"));

        RouteBuilder builder = new RouteBuilder("/south").stop("Lake");
        for (int i = 1; i <= 3; i++) {
            builder.stop("Hill " + i);
            if (i == 2) {
                builder.fare("Hill " + i, 7);
            }
        }
        Route south = builder.build();
        System.out.println(south.stops + " " + south.fare("Lake", "Hill 2", "Hill 3"));

        try {
            new RouteBuilder("/west").stop("Farm").fare("Farm", -1).build();
        } catch (IllegalArgumentException e) {
            System.out.println("refused: " + e.getMessage());
        }
        try {
            new RouteBuilder("/east").circular(false).build();
        } catch (IllegalStateException e) {
            System.out.println("refused: " + e.getMessage());
        }
        try {
            south.setFare("Moon", 1);
        } catch (IllegalArgumentException e) {
            System.out.println("refused: " + e.getMessage());
        }
    }
}

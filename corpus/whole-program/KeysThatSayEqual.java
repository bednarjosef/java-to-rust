import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Towns that are the same if their names are, whatever roads each object of them has. */
public class KeysThatSayEqual {
    static class Town {
        final String name;
        final int zone;
        final List<Town> near = new ArrayList<>();
        int visits;

        Town(String name, int zone) {
            this.name = name;
            this.zone = zone;
        }

        void join(Town other) {
            near.add(other);
            other.near.add(this);
        }

        @Override
        public boolean equals(Object other) {
            if (this == other) {
                return true;
            }
            if (!(other instanceof Town)) {
                return false;
            }
            Town town = (Town) other;
            return zone == town.zone && name.equals(town.name);
        }

        @Override
        public int hashCode() {
            return 31 * name.hashCode() + zone;
        }

        @Override
        public String toString() {
            return name + zone;
        }
    }

    static class Trip {
        final Map<Town, Integer> cost = new LinkedHashMap<>();
        final Set<Town> closed = new HashSet<>();
        final Map<Town, List<Town>> from = new LinkedHashMap<>();

        void walk(Town start) {
            List<Town> open = new ArrayList<>();
            open.add(start);
            cost.put(start, 0);
            while (!open.isEmpty()) {
                Town town = open.remove(0);
                if (!closed.add(town)) {
                    continue;
                }
                town.visits++;
                for (Town next : town.near) {
                    int by = cost.get(town) + 1;
                    if (!cost.containsKey(next) || cost.get(next) > by) {
                        cost.put(next, by);
                        from.computeIfAbsent(next, n -> new ArrayList<>()).add(town);
                        open.add(next);
                    }
                }
            }
        }

        int costOf(Town town) {
            return cost.getOrDefault(town, -1);
        }
    }

    public static void main(String[] args) {
        Town a = new Town("a", 1);
        Town b = new Town("b", 1);
        Town c = new Town("c", 2);
        Town far = new Town("far", 9);
        a.join(b);
        b.join(c);
        Trip trip = new Trip();
        trip.walk(a);
        System.out.println(trip.costOf(new Town("c", 2)) + " " + trip.costOf(new Town("c", 1)) + " " + trip.costOf(far));
        System.out.println(trip.closed.contains(new Town("b", 1)) + " " + trip.closed.size() + " " + trip.closed.contains(far));
        for (Map.Entry<Town, Integer> e : trip.cost.entrySet()) {
            System.out.println(e.getKey() + ": " + e.getValue() + " " + e.getKey().visits);
        }
        for (Town town : trip.from.keySet()) {
            System.out.println(town + " from " + trip.from.get(town));
        }

        // The key that was there first stays, and the value is the new one.
        Town again = new Town("b", 1);
        again.visits = 100;
        Integer before = trip.cost.put(again, 7);
        System.out.println(before + " " + trip.cost.get(b) + " " + trip.cost.size());
        System.out.println(trip.cost.put(far, 5) + " " + trip.cost.putIfAbsent(new Town("far", 9), 6) + " " + trip.costOf(far));
        int visits = 0;
        for (Town town : trip.cost.keySet()) {
            visits += town.visits;
        }
        System.out.println(visits + " " + trip.cost.keySet());
        System.out.println(trip.cost.remove(new Town("a", 1)) + " " + trip.cost.remove(a) + " " + trip.cost.keySet());
        Set<Town> order = new LinkedHashSet<>();
        for (Town town : List.of(c, a, again, b, new Town("c", 2))) {
            System.out.print(order.add(town) + " ");
        }
        System.out.println(order.remove(new Town("a", 1)) + " " + order.remove(far) + " " + order);
        order.clear();
        System.out.println(order.isEmpty() + " " + order.size());
    }
}

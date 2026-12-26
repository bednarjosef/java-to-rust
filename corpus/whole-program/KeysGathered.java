import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.stream.Collectors;

/** Containers whose keys several places share and that say themselves what is equal, filled at once. */
public class KeysGathered {
    static class Sign {
        final String text;
        int read;

        Sign(String text) {
            this.text = text;
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Sign s && s.text.equalsIgnoreCase(text);
        }

        @Override
        public int hashCode() {
            return text.toLowerCase().hashCode();
        }
    }

    static class Road {
        final List<Sign> signs = new ArrayList<>();
        final Map<Sign, Integer> counts = new LinkedHashMap<>();
        final Map<Sign, String> notes = new HashMap<>();
        final Set<Sign> seen = new HashSet<>();

        Sign put(String text) {
            Sign sign = new Sign(text);
            signs.add(sign);
            return sign;
        }

        void pass() {
            for (Sign sign : signs) {
                sign.read++;
                counts.merge(sign, 1, Integer::sum);
                notes.merge(sign, sign.text, (old, more) -> old + "+" + more);
            }
            seen.addAll(signs);
        }

        int best() {
            int best = 0;
            for (Map.Entry<Sign, Integer> e : counts.entrySet()) {
                best = Math.max(best, e.getValue() * 10 + e.getKey().read);
            }
            return best;
        }
    }

    public static void main(String[] args) {
        Road road = new Road();
        Sign stop = road.put("Stop");
        Sign slow = road.put("Slow");
        road.put("STOP");
        road.pass();
        stop.read += 3;
        System.out.println(road.counts.size() + " " + road.best() + " " + road.notes.get(stop) + " " + road.notes.get(new Sign("slow")));
        Set<Sign> copy = new HashSet<>(road.signs);
        System.out.println(copy.size() + " " + road.seen.size() + " " + copy.contains(new Sign("stop")) + " " + copy.contains(new Sign("go")));
        Set<Sign> long_ = road.signs.stream().filter(s -> s.text.length() == 4).collect(Collectors.toSet());
        Map<Sign, Integer> all = new HashMap<>(road.counts);
        Map<Sign, Integer> more = new HashMap<>();
        more.put(new Sign("Go"), 7);
        more.put(new Sign("SLOW"), 9);
        all.putAll(more);
        System.out.println(long_.size() + " " + all.size() + " " + all.get(slow) + " " + all.get(stop) + " " + road.counts.get(slow));
        Set<Sign> two = Set.of(stop, slow);
        Map<Sign, String> named = Map.of(stop, "s", slow, "l");
        System.out.println(two.contains(new Sign("SLOW")) + " " + named.get(new Sign("sLOW")) + " " + two.size() + " " + all.merge(slow, 1, Integer::sum));
    }
}

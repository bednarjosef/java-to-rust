import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Classes whose objects are a few constants, told apart by which one it is, as before Java had enums. */
public class ObjectsAsConstants {
    static final class Level {
        static final Level LOW = new Level("low", 1);
        static final Level MIDDLE = new Level("middle", 5);
        static final Level HIGH = new Level("high", 9);

        private final String name;
        private final int weight;

        private Level(String name, int weight) {
            this.name = name;
            this.weight = weight;
        }

        Level next() {
            return this == LOW ? MIDDLE : HIGH;
        }

        static Level of(int weight) {
            for (Level level : List.of(LOW, MIDDLE, HIGH)) {
                if (weight <= level.weight) {
                    return level;
                }
            }
            return null;
        }

        @Override
        public String toString() {
            return name + "(" + weight + ")";
        }
    }

    static final class Place {
        static final Place HERE = new Place();

        private Place() {}

        String name() {
            return "here";
        }

        static Place of(boolean known) {
            return known ? HERE : null;
        }
    }

    public static void main(String[] args) {
        Map<Level, Integer> counts = new HashMap<>();
        int unknown = 0;
        for (int i = 0; i < 12; i++) {
            Level level = Level.of(i);
            if (level == null) {
                unknown++;
            } else {
                counts.merge(level, 1, Integer::sum);
            }
        }
        Map<String, Integer> shown = new LinkedHashMap<>();
        for (Level level = Level.LOW; ; level = level.next()) {
            shown.put(level.toString(), counts.get(level));
            if (level == Level.HIGH) {
                break;
            }
        }
        System.out.println(shown + " " + unknown);
        Place place = Place.of(args.length == 0);
        System.out.println((place == Place.HERE) + " " + place.name() + " " + (Place.of(args.length > 0) == place));
    }
}

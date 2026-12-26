import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Objects that there is one of and that are made when someone asks for them first. */
public class MadeWhenAsked {
    static final class Registry {
        private static Registry instance;

        private final Map<String, Integer> numbers = new HashMap<>();
        private final List<String> names = new ArrayList<>();
        private int asked;

        private Registry() {
            System.out.println("a registry");
            add("one");
        }

        static Registry get() {
            if (instance == null) {
                instance = new Registry();
            }
            instance.asked++;
            return instance;
        }

        int add(String name) {
            Integer known = numbers.get(name);
            if (known != null) {
                return known;
            }
            numbers.put(name, names.size());
            names.add(name);
            return names.size() - 1;
        }
    }

    static final class Terrain {
        private static volatile Terrain standard;

        final int width;
        final int height;
        private final int[] cells;

        private Terrain(int width, int height, int[] cells) {
            if (cells.length != width * height) {
                throw new IllegalArgumentException("expected " + width * height + " cells, got " + cells.length);
            }
            this.width = width;
            this.height = height;
            this.cells = cells;
        }

        static Terrain standard() {
            Terrain cached = standard;
            if (cached == null) {
                synchronized (Terrain.class) {
                    cached = standard;
                    if (cached == null) {
                        cached = load("0 1 1 0;0 2 1 0;3 0 0 1");
                        standard = cached;
                    }
                }
            }
            return cached;
        }

        private static Terrain load(String text) {
            String[] rows = text.split(";");
            int width = rows[0].split(" ").length;
            int[] cells = new int[width * rows.length];
            int at = 0;
            for (String row : rows) {
                for (String cell : row.split(" ")) {
                    cells[at++] = Integer.parseInt(cell);
                }
            }
            System.out.println("a terrain of " + width + " by " + rows.length);
            return new Terrain(width, rows.length, cells);
        }

        int cell(int x, int y) {
            return x >= 0 && y >= 0 && x < width && y < height ? cells[y * width + x] : -1;
        }

        int around(int x, int y) {
            int sum = 0;
            for (int dy = -1; dy <= 1; dy++) {
                for (int dx = -1; dx <= 1; dx++) {
                    sum += Math.max(cell(x + dx, y + dy), 0);
                }
            }
            return sum;
        }
    }

    /** Only one place asks for them, and hands them on. */
    static final class Settings {
        private static Settings loaded;

        private final Map<String, String> values = new HashMap<>();
        private int reads;
        private int misses;

        private Settings(String text) {
            for (String part : text.split(",")) {
                String[] pair = part.split("=");
                values.put(pair[0], pair[1]);
            }
            System.out.println(values.size() + " settings");
        }

        static Settings loaded() {
            if (loaded == null) {
                synchronized (Settings.class) {
                    if (loaded == null) {
                        loaded = read("steps=4,name=Ada,limit=9");
                    }
                }
            }
            return loaded;
        }

        private static Settings read(String text) {
            if (text.isEmpty()) {
                throw new IllegalStateException("no settings");
            }
            return new Settings(text);
        }

        int number(String name, int otherwise) {
            reads++;
            String value = values.get(name);
            if (value == null) {
                misses++;
                return otherwise;
            }
            return Integer.parseInt(value);
        }
    }

    static int walk(int steps) {
        int x = 0;
        int y = 0;
        int cost = 0;
        for (int i = 0; i < steps; i++) {
            x = (x + 1) % Terrain.standard().width;
            y = (y + x) % Terrain.standard().height;
            cost += Terrain.standard().cell(x, y) + Terrain.standard().around(x, y);
            Registry.get().add("cost " + cost % 5);
        }
        return cost;
    }

    public static void main(String[] args) {
        System.out.println("start");
        Settings settings = Settings.loaded();
        System.out.println(walk(settings.number("steps", 3)));
        System.out.println(walk(settings.number("strides", 12)));
        System.out.println(settings.reads + " reads, " + settings.misses + " misses");
        Registry registry = Registry.get();
        System.out.println(registry.add("cost 2") + " " + registry.add("one") + " " + registry.names.size());
        for (String name : Registry.get().names) {
            System.out.println(name + " " + Registry.get().numbers.get(name));
        }
        System.out.println(Registry.get().asked > 15);
    }
}

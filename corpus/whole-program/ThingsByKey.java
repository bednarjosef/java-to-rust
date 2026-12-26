import java.util.HashMap;
import java.util.Map;

/** A registry with things of unlike kinds, each under a key of its own that knows its kind. */
public class ThingsByKey {
    static class Key<T> {
    }

    interface Maker<T> {
        T make(Registry r);
    }

    static class Registry {
        private final Map<Key<?>, Object> all = new HashMap<>();

        <T> void put(Key<T> key, T thing) {
            Object old = all.put(key, thing);
            if (old != null && !(old instanceof Maker<?>) && old != thing) {
                throw new IllegalStateException("there is one already");
            }
        }

        <T> void later(Key<T> key, Maker<T> maker) {
            if (all.put(key, maker) != null) {
                throw new IllegalStateException("there is one already");
            }
        }

        @SuppressWarnings("unchecked")
        <T> T get(Key<T> key) {
            Object o = all.get(key);
            if (o instanceof Maker<?> maker) {
                o = maker.make(this);
                if (all.get(key) != o) {
                    throw new IllegalStateException("made, and not kept");
                }
            }
            return (T) o;
        }
    }

    static class Names {
        static final Key<Names> KEY = new Key<>();
        private final Map<String, Integer> numbers = new HashMap<>();

        Names(Registry r) {
            r.put(KEY, this);
        }

        static Names of(Registry r) {
            Names there = r.get(KEY);
            return there == null ? new Names(r) : there;
        }

        int number(String name) {
            return numbers.computeIfAbsent(name, n -> numbers.size() + 1);
        }
    }

    static class Log {
        static final Key<Log> KEY = new Key<>();
        final StringBuilder text = new StringBuilder();
        final Names names;

        Log(Registry r) {
            r.put(KEY, this);
            names = Names.of(r);
        }

        static Log of(Registry r) {
            Log there = r.get(KEY);
            return there == null ? new Log(r) : there;
        }

        void say(String what) {
            text.append(names.number(what)).append(' ').append(what).append('\n');
        }
    }

    static class Options {
        static final Key<Options> KEY = new Key<>();
        final int width;

        Options(Registry r, int width) {
            this.width = width;
            r.put(KEY, this);
        }
    }

    public static void main(String[] args) {
        Registry r = new Registry();
        r.later(Options.KEY, all -> new Options(all, 80));
        Log.of(r).say("one");
        Log.of(r).say("two");
        Names.of(r).number("three");
        Log.of(r).say("three");
        Log.of(r).say("one");
        System.out.print(Log.of(r).text);
        System.out.println(r.get(Options.KEY).width + " " + (Log.of(r) == Log.of(r)));
        r.put(Log.KEY, Log.of(r));
        try {
            new Log(r);
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
    }
}

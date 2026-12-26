import java.util.*;
import java.util.function.*;

public class ShelfOfMakers {
    interface Maker<T> { T make(Shelf shelf); }
    static class Shelf {
        private final Map<String, Object> things = new HashMap<>();
        <T> void put(String key, Maker<T> maker) {
            Object old = things.put(key, maker);
            if (old != null) throw new IllegalStateException("twice: " + key);
        }
        @SuppressWarnings("unchecked")
        <T> T get(String key) {
            Object o = things.get(key);
            if (o instanceof Maker<?> maker) {
                o = maker.make(this);
                things.put(key, o);
                if (o instanceof Maker<?>) throw new AssertionError("a maker of makers");
                if (things.get(key) != o) throw new AssertionError("another one");
                System.out.println("made " + key);
            }
            return (T) o;
        }
    }
    static class Names { final List<String> all = new ArrayList<>(); Names(Shelf shelf) { shelf.things.put("names", this); } void add(String n) { all.add(n); } }
    static class Log { final Names names; int lines; Log(Shelf s) { s.things.put("log", this); names = s.get("names"); }
        void say(String what) { lines++; names.add(what); System.out.println(lines + ": " + what); } }
    public static void main(String[] args) {
        Shelf shelf = new Shelf();
        shelf.put("log", s -> new Log(s));
        shelf.put("names", s -> new Names(s));
        Log log = shelf.get("log");
        log.say("one");
        Log again = shelf.get("log");
        again.say("two");
        Names names = shelf.get("names");
        System.out.println(names.all + " " + (log == again));
    }
}

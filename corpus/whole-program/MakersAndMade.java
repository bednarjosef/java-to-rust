import java.util.*;
import java.util.function.*;

/** A table that holds either the made thing or what makes it, and is asked for the same one again. */
public class MakersAndMade {
    static class Key {
        final String name;
        Key(String name) { this.name = name; }
    }

    static class Lamp {
        int uses;
        void light() { uses++; }
    }

    static class Bell {
        final Lamp lamp;
        Bell(Lamp lamp) { this.lamp = lamp; }
        int ring() { lamp.light(); return lamp.uses; }
    }

    static class Store {
        final Map<Key, Object> things = new HashMap<>();
        final Object[] seen = new Object[8];
        int count;

        void put(Key key, Object value) {
            Object old = things.put(key, value);
            if (old != null && old != value) System.out.println("replaced " + key.name);
        }

        Object get(Key key) {
            Object found = things.get(key);
            if (found instanceof Supplier<?> maker) {
                found = maker.get();
                put(key, found);
                System.out.println("made " + key.name + " " + (things.get(key) == found));
            }
            note(found);
            return found;
        }

        void note(Object thing) {
            for (int i = 0; i < count; i++) if (seen[i] == thing) return;
            seen[count++] = thing;
        }
    }

    public static void main(String[] args) {
        Store store = new Store();
        Key lamp = new Key("lamp"), bell = new Key("bell"), word = new Key("word");
        store.put(lamp, (Supplier<Object>) () -> new Lamp());
        store.put(bell, (Supplier<Object>) () -> new Bell((Lamp) store.get(lamp)));
        store.put(word, "hello");
        Bell first = (Bell) store.get(bell);
        System.out.println(first.ring() + first.ring());
        System.out.println(store.get(bell) == first);
        System.out.println(((Lamp) store.get(lamp)).uses);
        System.out.println(store.get(word) + " " + store.count);
        Supplier<Object> none = () -> "none";
        store.put(word, none);
        store.put(word, none);
        store.note(none);
        store.note(none);
        System.out.println(store.count);
    }
}

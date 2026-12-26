import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;
import java.util.TreeMap;

/** An object that copies itself with its arrays, and puts copies of what is in them into the new ones. */
public class SettingsCopied implements Cloneable {
    static final class Marks implements Cloneable {
        private int[] places = {1, 2};

        Marks copy() {
            Marks copy = new Marks();
            copy.places = places.length == 0 ? places : places.clone();
            return copy;
        }

        @Override
        public String toString() {
            return "marks" + Arrays.toString(places);
        }
    }

    private String[] names = new String[2];
    private Object[] values = new Object[2];
    private int size;

    SettingsCopied put(String name, Object value) {
        int at = find(name);
        if (at < 0) {
            if (size == names.length) {
                names = Arrays.copyOf(names, size * 2);
                values = Arrays.copyOf(values, size * 2);
            }
            at = size++;
            names[at] = name;
        }
        values[at] = value;
        return this;
    }

    Object get(String name) {
        int at = find(name);
        return at < 0 ? null : values[at];
    }

    private int find(String name) {
        for (int i = 0; i < size; i++) {
            if (names[i].equals(name)) {
                return i;
            }
        }
        return -1;
    }

    @Override
    @SuppressWarnings("unchecked")
    public SettingsCopied clone() {
        SettingsCopied clone;
        try {
            clone = (SettingsCopied) super.clone();
        } catch (CloneNotSupportedException e) {
            throw new RuntimeException(e);
        }
        clone.names = Arrays.copyOf(names, size);
        clone.values = Arrays.copyOf(values, size);
        int i = find("more");
        if (i >= 0) {
            clone.values[i] = new HashMap<>((Map<String, Object>) values[i]);
        }
        i = find("marks");
        if (i >= 0) {
            clone.values[i] = ((Marks) values[i]).copy();
        }
        return clone;
    }

    @Override
    @SuppressWarnings("unchecked")
    public String toString() {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < size; i++) {
            Object value = values[i] instanceof Map ? new TreeMap<>((Map<String, Object>) values[i]) : values[i];
            out.append(names[i]).append('=').append(value).append(' ');
        }
        return out.toString().trim();
    }

    @SuppressWarnings("unchecked")
    public static void main(String[] args) {
        Map<String, Object> more = new HashMap<>();
        more.put("depth", 3);
        more.put("title", "first");
        SettingsCopied first = new SettingsCopied().put("id", "a1").put("more", more).put("marks", new Marks());
        SettingsCopied second = first.clone().put("id", "b2").put("last", "x");
        ((Map<String, Object>) second.get("more")).put("title", "second");
        ((Marks) second.get("marks")).places[0] = 9;
        System.out.println(first);
        System.out.println(second);
        System.out.println(first.size + " " + second.size + " " + first.get("last"));
    }
}

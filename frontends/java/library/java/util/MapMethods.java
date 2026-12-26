package library.java.util;

import java.util.Map;

/** Methods of {@code java.util.Map}. */
public final class MapMethods {
    private MapMethods() {}

    /** Gives a key that is there another value; the one that it had. */
    public static <K, V> V replace(Map<K, V> map, K key, V value) {
        return map.containsKey(key) ? map.put(key, value) : null;
    }

    public static <K, V> boolean replace(Map<K, V> map, K key, V from, V to) {
        if (!map.containsKey(key) || !from.equals(map.get(key))) {
            return false;
        }
        map.put(key, to);
        return true;
    }

    public static <K, V> boolean remove(Map<K, V> map, Object key, Object value) {
        if (!map.containsKey(key) || !value.equals(map.get(key))) {
            return false;
        }
        map.remove(key);
        return true;
    }
}

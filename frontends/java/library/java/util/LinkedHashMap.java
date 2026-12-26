package library.java.util;

import java.util.Collection;
import java.util.Map;
import java.util.Set;
import java.util.function.BiConsumer;
import java.util.function.BiFunction;
import java.util.function.Function;

/**
 * The superclass of a program's own linked hash maps, which can give up their eldest entry and keep
 * the entries in the order of their last use. Being abstract, it stands only for a superclass.
 */
public abstract class LinkedHashMap<K, V> implements Map<K, V> {
    private final java.util.LinkedHashMap<K, V> entries = new java.util.LinkedHashMap<>();
    private final boolean byUse;

    public LinkedHashMap() {
        this.byUse = false;
    }

    public LinkedHashMap(int capacity) {
        this.byUse = false;
    }

    public LinkedHashMap(int capacity, float load) {
        this.byUse = false;
    }

    public LinkedHashMap(int capacity, float load, boolean byUse) {
        this.byUse = byUse;
    }

    /** What is in it now, in the library's own map. */
    public final Map<K, V> all() {
        return new java.util.LinkedHashMap<>(entries);
    }

    protected boolean removeEldestEntry(Map.Entry<K, V> eldest) {
        return false;
    }

    /** The entry becomes the youngest, where the order is that of use. */
    private void use(K key, V value) {
        if (byUse) {
            entries.remove(key);
            entries.put(key, value);
        }
    }

    private void insert(K key, V value) {
        entries.put(key, value);
        Map.Entry<K, V> eldest = entries.firstEntry();
        if (removeEldestEntry(eldest)) {
            entries.remove(eldest.getKey());
        }
    }

    @Override
    @SuppressWarnings("unchecked")
    public V get(Object key) {
        V value = entries.get(key);
        if (byUse && entries.containsKey(key)) {
            use((K) key, value);
        }
        return value;
    }

    @Override
    public V getOrDefault(Object key, V other) {
        return entries.containsKey(key) ? get(key) : other;
    }

    @Override
    public V put(K key, V value) {
        return place(key, value);
    }

    /** What `put` does, for those that do not go through one of the program's own. */
    private V place(K key, V value) {
        if (!entries.containsKey(key)) {
            insert(key, value);
            return null;
        }
        V before = entries.put(key, value);
        use(key, value);
        return before;
    }

    @Override
    public V putIfAbsent(K key, V value) {
        V before = entries.get(key);
        if (before == null) {
            return place(key, value);
        }
        use(key, before);
        return before;
    }

    @Override
    public V computeIfAbsent(K key, Function<? super K, ? extends V> make) {
        V before = entries.get(key);
        if (before != null) {
            use(key, before);
            return before;
        }
        V value = make.apply(key);
        if (value != null) {
            place(key, value);
        }
        return value;
    }

    @Override
    public V computeIfPresent(K key, BiFunction<? super K, ? super V, ? extends V> change) {
        V before = entries.get(key);
        return before == null ? null : settle(key, before, change.apply(key, before));
    }

    @Override
    public V compute(K key, BiFunction<? super K, ? super V, ? extends V> change) {
        V before = entries.get(key);
        return settle(key, before, change.apply(key, before));
    }

    @Override
    public V merge(K key, V value, BiFunction<? super V, ? super V, ? extends V> join) {
        V before = entries.get(key);
        return settle(key, before, before == null ? value : join.apply(before, value));
    }

    private V settle(K key, V before, V value) {
        if (value != null) {
            place(key, value);
        } else if (before != null) {
            entries.remove(key);
        }
        return value;
    }

    @Override
    public V remove(Object key) {
        return entries.remove(key);
    }

    @Override
    public void putAll(Map<? extends K, ? extends V> others) {
        for (Map.Entry<? extends K, ? extends V> e : others.entrySet()) {
            place(e.getKey(), e.getValue());
        }
    }

    @Override
    public boolean containsKey(Object key) {
        return entries.containsKey(key);
    }

    @Override
    public boolean containsValue(Object value) {
        return entries.containsValue(value);
    }

    @Override
    public int size() {
        return entries.size();
    }

    @Override
    public boolean isEmpty() {
        return entries.isEmpty();
    }

    @Override
    public void clear() {
        entries.clear();
    }

    @Override
    public Set<K> keySet() {
        return entries.keySet();
    }

    @Override
    public Collection<V> values() {
        return entries.values();
    }

    @Override
    public Set<Map.Entry<K, V>> entrySet() {
        return entries.entrySet();
    }

    @Override
    public void forEach(BiConsumer<? super K, ? super V> use) {
        entries.forEach(use);
    }

    @Override
    public boolean equals(Object other) {
        return other instanceof LinkedHashMap<?, ?> map && entries.equals(map.entries);
    }

    @Override
    public int hashCode() {
        return entries.hashCode();
    }

    @Override
    public String toString() {
        return entries.toString();
    }
}
